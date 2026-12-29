//! Tree-shaped schema-descriptor materialization — the engine's
//! `leptris_plan_*` face (`leptris/descriptor.h`).
//!
//! Compile a plan tree once ([`Descriptor::build`]), then materialize
//! a whole subtree against it in ONE native pass ([`Descriptor::walk`])
//! — no per-element host calls. Children the plan does not describe are
//! skipped; matches within a row keep document order, and child values
//! are emitted in plan-row order.
//!
//! ```no_run
//! use leptris::plan::{Descriptor, NodeSpec};
//! use leptris::Document;
//!
//! let descriptor = Descriptor::build(
//!     NodeSpec::new("catalog")
//!         .attr("version", 1)
//!         .nested("item", NodeSpec::new("item").attr("id", 2).scalar("title", 3)),
//! )
//! .unwrap();
//!
//! let doc = Document::parse(
//!     b"<catalog version='1'><item id='a'><title>Alpha</title></item></catalog>",
//! )
//! .unwrap();
//! let walk = descriptor.walk(&doc).unwrap();
//!
//! assert_eq!(walk.attribute("version"), Some("1"));
//! let item = walk.at(0).unwrap(); // the nested row's first match
//! assert_eq!(item.attribute("id"), Some("a"));
//! assert_eq!(item.at(0).unwrap().string(), Some("Alpha"));
//! ```
//!
//! The `#[repr(C)]` plan records this module packs live in [`crate::ffi`];
//! the layout gate in this module's unit tests compares every row size
//! against the loaded engine's own `leptris_plan_*_row_size`
//! introspection, so the ABI never drifts silently.

use std::ffi::{CStr, CString};
use std::marker::PhantomData;
use std::mem::size_of;
use std::os::raw::c_char;

use crate::{ffi, Document, Element, Error, Result};

/// Namespace binding for an element or attribute row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Ns {
    /// Wire-name matching only: bind elements with no namespace
    /// (attributes by their exact wire spelling).
    #[default]
    None,
    /// Bind by resolved namespace URI; `prefix` is the intended wire
    /// prefix for serialized output.
    Exact { uri: String, prefix: Option<String> },
    /// Any namespace.
    Any,
    /// Match the UNPREFIXED spelling regardless of the effective
    /// namespace URI (element rows only).
    Unqualified,
}

impl Ns {
    fn form(&self) -> u8 {
        match self {
            Ns::None => ffi::LEPTRIS_PLAN_NS_NONE,
            Ns::Exact { .. } => ffi::LEPTRIS_PLAN_NS_EXACT,
            Ns::Any => ffi::LEPTRIS_PLAN_NS_ANY,
            Ns::Unqualified => ffi::LEPTRIS_PLAN_NS_UNQUALIFIED,
        }
    }

    fn uri(&self) -> Option<&str> {
        match self {
            Ns::Exact { uri, .. } => Some(uri.as_str()),
            _ => None,
        }
    }

    fn prefix(&self) -> Option<&str> {
        match self {
            Ns::Exact { prefix, .. } => prefix.as_deref(),
            _ => None,
        }
    }
}

/// How an attribute row reads its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AttrKind {
    /// One value per matching attribute (the usual case).
    #[default]
    Scalar,
    /// Repeated matches, emitted as one collection value.
    Collection,
    /// Escape hatch: raw value + byte position + tag echo.
    Callback,
}

/// One attribute binding row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttrRow {
    pub name: String,
    pub kind: AttrKind,
    /// Host-defined tag, echoed back verbatim on every value the row
    /// binds (`1` = integer, `2` = float, `3` = boolean is the house
    /// convention; 0 = untagged).
    pub type_tag: u8,
    /// (attribute name, expected value) pairs — every pair must match.
    pub predicates: Vec<(String, String)>,
    pub ns: Ns,
}

impl AttrRow {
    pub fn new(name: &str, type_tag: u8) -> AttrRow {
        AttrRow {
            name: name.to_string(),
            kind: AttrKind::Scalar,
            type_tag,
            predicates: Vec::new(),
            ns: Ns::None,
        }
    }

    pub fn kind(mut self, kind: AttrKind) -> AttrRow {
        self.kind = kind;
        self
    }

    /// Bind only when the attribute's value equals `expected`.
    pub fn predicate(mut self, expected: &str) -> AttrRow {
        self.predicates
            .push((self.name.clone(), expected.to_string()));
        self
    }

    pub fn ns(mut self, ns: Ns) -> AttrRow {
        self.ns = ns;
        self
    }
}

/// How a child row reads a named child element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Child {
    /// Text content read.
    Scalar,
    /// Repeated matches, emitted as one collection value.
    Collection,
    /// Recurse into the nested plan — one value per matching child.
    Nested(NodeSpec),
    /// Verbatim serialized subtree.
    Raw,
    /// Mixed-content text runs, in document order.
    Content,
    /// Escape hatch: raw value + byte position + tag echo.
    Callback,
    /// The remainder bucket: every element child no named sibling row
    /// bound. With a plan, members walk through it; without one they
    /// emit RAW serialized subtrees.
    Wildcard(Option<Box<NodeSpec>>),
}

impl Child {
    fn kind(&self) -> u8 {
        match self {
            Child::Scalar => ffi::LEPTRIS_PLAN_KIND_SCALAR,
            Child::Collection => ffi::LEPTRIS_PLAN_KIND_COLLECTION,
            Child::Nested(_) => ffi::LEPTRIS_PLAN_KIND_NESTED,
            Child::Raw => ffi::LEPTRIS_PLAN_KIND_RAW,
            Child::Content => ffi::LEPTRIS_PLAN_KIND_CONTENT,
            Child::Callback => ffi::LEPTRIS_PLAN_KIND_CALLBACK,
            Child::Wildcard(_) => ffi::LEPTRIS_PLAN_KIND_WILDCARD,
        }
    }
}

/// One child binding row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildRow {
    /// The wire name the row binds (ignored by [`Child::Content`]).
    pub name: String,
    pub type_tag: u8,
    pub child: Child,
    pub ns: Ns,
    /// (attribute name, expected value) pairs — every pair must match.
    pub predicates: Vec<(String, String)>,
}

impl ChildRow {
    pub fn new(name: &str, type_tag: u8, child: Child) -> ChildRow {
        ChildRow {
            name: name.to_string(),
            type_tag,
            child,
            ns: Ns::None,
            predicates: Vec::new(),
        }
    }

    pub fn ns(mut self, ns: Ns) -> ChildRow {
        self.ns = ns;
        self
    }

    /// Bind only when the child's attribute `name` equals `expected`.
    pub fn predicate(mut self, name: &str, expected: &str) -> ChildRow {
        self.predicates
            .push((name.to_string(), expected.to_string()));
        self
    }
}

/// A plan under construction — the root spec handed to
/// [`Descriptor::build`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NodeSpec {
    name: String,
    /// Host-defined tag echoed on every value bound by the CHILD row
    /// that points at this plan.
    tag: u8,
    ns: Ns,
    flags: u16,
    attrs: Vec<AttrRow>,
    children: Vec<ChildRow>,
}

impl NodeSpec {
    pub fn new(name: &str) -> NodeSpec {
        NodeSpec {
            name: name.to_string(),
            ..NodeSpec::default()
        }
    }

    /// Set the tag the pointing child row echoes on this plan's values.
    pub fn tag(mut self, tag: u8) -> NodeSpec {
        self.tag = tag;
        self
    }

    /// Set the plan's namespace binding.
    pub fn ns(mut self, ns: Ns) -> NodeSpec {
        self.ns = ns;
        self
    }

    /// OR plan flags in (the `LEPTRIS_PLAN_FLAG_*` bits in [`crate::ffi`]:
    /// mixed content, ordered, CDATA, ns-lenient, order spine).
    pub fn flags(mut self, flags: u16) -> NodeSpec {
        self.flags |= flags;
        self
    }

    /// Bind an attribute by wire name.
    pub fn attr(self, name: &str, type_tag: u8) -> NodeSpec {
        self.attr_row(AttrRow::new(name, type_tag))
    }

    /// Bind an attribute through a full row (kind, predicates, ns form).
    pub fn attr_row(mut self, row: AttrRow) -> NodeSpec {
        self.attrs.push(row);
        self
    }

    /// Add a child row through a full row (ns form, predicates).
    pub fn child_row(mut self, row: ChildRow) -> NodeSpec {
        self.children.push(row);
        self
    }

    /// Add a child row.
    pub fn child(self, name: &str, type_tag: u8, child: Child) -> NodeSpec {
        self.child_row(ChildRow::new(name, type_tag, child))
    }

    /// Add a scalar child row.
    pub fn scalar(self, name: &str, type_tag: u8) -> NodeSpec {
        self.child(name, type_tag, Child::Scalar)
    }

    /// Add a collection child row.
    pub fn collection(self, name: &str, type_tag: u8) -> NodeSpec {
        self.child(name, type_tag, Child::Collection)
    }

    /// Add a nested child row (one value per matching child).
    pub fn nested(self, name: &str, spec: NodeSpec) -> NodeSpec {
        self.child(name, 0, Child::Nested(spec))
    }

    /// Add a RAW child row (serialized subtree).
    pub fn raw(self, name: &str) -> NodeSpec {
        self.child(name, 0, Child::Raw)
    }

    /// Add a mixed-content child row (no wire name — content rows bind
    /// the text runs between elements).
    pub fn content(self) -> NodeSpec {
        self.child("", 0, Child::Content)
    }

    /// Add a CALLBACK child row.
    pub fn callback(self, name: &str, type_tag: u8) -> NodeSpec {
        self.child(name, type_tag, Child::Callback)
    }

    /// Add the remainder-bucket row (see [`Child::Wildcard`]).
    pub fn wildcard(self, name: &str, type_tag: u8) -> NodeSpec {
        self.child(name, type_tag, Child::Wildcard(None))
    }
}

/// A compiled descriptor. Owns the engine plan; freed on drop.
pub struct Descriptor {
    raw: *mut ffi::LeptrisPlan,
}

impl Descriptor {
    /// Compile a plan tree. The engine deep-copies every plan, string
    /// and array, so nothing of the spec survives the call.
    pub fn build(spec: NodeSpec) -> Result<Descriptor> {
        // The #1490 size discipline: a binding row SMALLER than the
        // loaded engine's shifts every row after the first, and an ABI
        // version mismatch means the record shapes disagree.
        if unsafe { ffi::leptris_plan_abi_version() } != ffi::LEPTRIS_PLAN_ABI_VERSION
            || size_of::<ffi::LeptrisPlanSpec>() < unsafe { ffi::leptris_plan_spec_struct_size() }
            || size_of::<ffi::LeptrisElementPlan>()
                < unsafe { ffi::leptris_plan_element_row_size() }
            || size_of::<ffi::LeptrisChildPlan>() < unsafe { ffi::leptris_plan_child_row_size() }
            || size_of::<ffi::LeptrisAttrPlan>() < unsafe { ffi::leptris_plan_attr_row_size() }
            || size_of::<ffi::LeptrisAttrPredicate>()
                < unsafe { ffi::leptris_plan_predicate_row_size() }
        {
            return Err(Error::NotImplemented);
        }

        let mut packer = Packer::default();
        packer.emit(&spec);
        let packed = packer.spec();
        let mut status: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
        let raw = unsafe { ffi::leptris_plan_build(&packed, &mut status) };
        if raw.is_null() {
            return Err(Error::from_status(status));
        }
        Ok(Descriptor { raw })
    }

    /// Walk the document's root element against this plan in one
    /// native pass. The result is standalone (every string is copied)
    /// and outlives the document.
    pub fn walk(&self, doc: &Document) -> Result<Walk> {
        let ctx = unsafe { ffi::leptris_document_root(doc.raw) };
        if ctx.is_null() {
            return Err(Error::InvalidArg);
        }
        self.walk_at(doc, ctx)
    }

    /// Walk the subtree rooted at `element` — the root plan applies to
    /// `element` itself (attribute rows read its attributes, child rows
    /// bind its children). Returns [`Error::InvalidArg`] if the element
    /// belongs to a different document.
    pub fn walk_subtree(&self, doc: &Document, element: &Element<'_>) -> Result<Walk> {
        if !std::ptr::eq(doc, element.doc) {
            return Err(Error::InvalidArg);
        }
        self.walk_at(doc, element.raw)
    }

    fn walk_at(&self, doc: &Document, ctx: *mut ffi::LeptrisElement) -> Result<Walk> {
        let mut status: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
        let raw = unsafe { ffi::leptris_plan_walk(doc.raw, ctx, self.raw, &mut status) };
        if raw.is_null() {
            return Err(Error::from_status(status));
        }
        Ok(Walk { raw })
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe { ffi::leptris_plan_free(self.raw) };
    }
}

/// A walk's result tree. Frees on drop; every reader borrows, so the
/// engine memory cannot be reached after the free. Subtree values ride
/// this tree's arena — only the root handle is released.
pub struct Walk {
    raw: *mut ffi::LeptrisPlanResult,
}

/// The kind of a value in a walk's result tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    /// An element binding: attributes plus child values.
    Element,
    /// A string value.
    Scalar,
    /// An ordered list of values.
    Collection,
    /// A serialized subtree string.
    Raw,
    /// A raw value plus byte position plus tag echo.
    Callback,
    /// A kind this binding does not name (the enum appends).
    Unknown(i32),
}

impl Walk {
    pub fn kind(&self) -> ValueKind {
        value_kind(self.raw)
    }

    /// Wire name of the plan row that produced this value.
    pub fn name(&self) -> Option<&str> {
        value_name(self.raw)
    }

    /// The producing row's `type_tag`, echoed verbatim.
    pub fn type_tag(&self) -> u8 {
        unsafe { ffi::leptris_plan_value_type_tag(self.raw) }
    }

    /// SCALAR / RAW / CALLBACK content.
    pub fn string(&self) -> Option<&str> {
        value_string(self.raw)
    }

    /// ELEMENT: child-value count. COLLECTION: item count.
    pub fn len(&self) -> usize {
        unsafe { ffi::leptris_plan_value_count(self.raw) }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The child value / collection item at `i`.
    pub fn at(&self, i: usize) -> Option<Value<'_>> {
        let raw = value_at(self.raw, i)?;
        Some(Value {
            raw,
            _life: PhantomData,
        })
    }

    /// Attribute value by wire name (`None` when absent).
    pub fn attribute(&self, name: &str) -> Option<&str> {
        value_attribute(self.raw, name)
    }
}

impl Drop for Walk {
    fn drop(&mut self) {
        unsafe { ffi::leptris_plan_result_free(self.raw) };
    }
}

/// One value in a walk's result tree, borrowing the walk that owns the
/// arena behind it.
pub struct Value<'a> {
    raw: *mut ffi::LeptrisPlanResult,
    _life: PhantomData<&'a Walk>,
}

impl Value<'_> {
    pub fn kind(&self) -> ValueKind {
        value_kind(self.raw)
    }

    /// Wire name of the plan row that produced this value.
    pub fn name(&self) -> Option<&str> {
        value_name(self.raw)
    }

    /// The producing row's `type_tag`, echoed verbatim.
    pub fn type_tag(&self) -> u8 {
        unsafe { ffi::leptris_plan_value_type_tag(self.raw) }
    }

    /// SCALAR / RAW / CALLBACK content.
    pub fn string(&self) -> Option<&str> {
        value_string(self.raw)
    }

    /// ELEMENT: child-value count. COLLECTION: item count.
    pub fn len(&self) -> usize {
        unsafe { ffi::leptris_plan_value_count(self.raw) }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// ELEMENT child value / COLLECTION item at `i`.
    pub fn at(&self, i: usize) -> Option<Value<'_>> {
        let raw = value_at(self.raw, i)?;
        Some(Value {
            raw,
            _life: PhantomData,
        })
    }

    /// ELEMENT: attribute value by wire name (`None` when absent).
    pub fn attribute(&self, name: &str) -> Option<&str> {
        value_attribute(self.raw, name)
    }

    /// CALLBACK: the source node's document byte offset (0 unknown).
    pub fn position(&self) -> usize {
        unsafe { ffi::leptris_plan_value_position(self.raw) }
    }

    /// `LEPTRIS_NODE_TYPE_*` of the value's source node, or 0 for
    /// ELEMENT/COLLECTION wrappers and synthesized text.
    pub fn node_kind(&self) -> u8 {
        unsafe { ffi::leptris_plan_value_node_kind(self.raw) }
    }

    /// Dense sibling rank inside the producing element (0 if unranked)
    /// — the document-order key when byte offsets are 0.
    pub fn order_index(&self) -> u32 {
        unsafe { ffi::leptris_plan_value_order_index(self.raw) }
    }
}

fn value_kind(raw: *mut ffi::LeptrisPlanResult) -> ValueKind {
    match unsafe { ffi::leptris_plan_value_kind(raw) } {
        ffi::LEPTRIS_PLAN_VALUE_ELEMENT => ValueKind::Element,
        ffi::LEPTRIS_PLAN_VALUE_SCALAR => ValueKind::Scalar,
        ffi::LEPTRIS_PLAN_VALUE_COLLECTION => ValueKind::Collection,
        ffi::LEPTRIS_PLAN_VALUE_RAW => ValueKind::Raw,
        ffi::LEPTRIS_PLAN_VALUE_CALLBACK => ValueKind::Callback,
        other => ValueKind::Unknown(other),
    }
}

fn value_name(raw: *mut ffi::LeptrisPlanResult) -> Option<&'static str> {
    unsafe {
        let p = ffi::leptris_plan_value_name(raw);
        (!p.is_null()).then(|| CStr::from_ptr(p).to_str().unwrap_or(""))
    }
}

fn value_string(raw: *mut ffi::LeptrisPlanResult) -> Option<&'static str> {
    unsafe {
        let p = ffi::leptris_plan_value_string(raw);
        (!p.is_null()).then(|| CStr::from_ptr(p).to_str().unwrap_or(""))
    }
}

fn value_at(raw: *mut ffi::LeptrisPlanResult, i: usize) -> Option<*mut ffi::LeptrisPlanResult> {
    if i >= unsafe { ffi::leptris_plan_value_count(raw) } {
        return None;
    }
    let v = unsafe { ffi::leptris_plan_value_at(raw, i) };
    (!v.is_null()).then_some(v)
}

fn value_attribute<'a>(raw: *mut ffi::LeptrisPlanResult, name: &str) -> Option<&'a str> {
    let c_name = CString::new(name).ok()?;
    unsafe {
        let p = ffi::leptris_plan_value_attribute(raw, c_name.as_ptr());
        (!p.is_null()).then(|| CStr::from_ptr(p).to_str().unwrap_or(""))
    }
}

/* ---- spec packing ------------------------------------------------------ */

/// Flattens a [`NodeSpec`] tree into the engine's plan-pool shape
/// (index 0 = root) and owns every anchored string and row array the
/// packed pointers borrow.
#[derive(Default)]
struct Packer {
    anchored: Vec<CString>,
    plans: Vec<ffi::LeptrisElementPlan>,
    attr_rows: Vec<Vec<ffi::LeptrisAttrPlan>>,
    child_rows: Vec<Vec<ffi::LeptrisChildPlan>>,
    predicate_rows: Vec<Vec<ffi::LeptrisAttrPredicate>>,
}

impl Packer {
    /// Anchor a string and return its borrowed pointer. Pushing to
    /// `anchored` may move the Vec, never a CString's heap buffer.
    fn anchor(&mut self, s: &str) -> *const c_char {
        let c = CString::new(s).expect("plan names and values are C-safe");
        let p = c.as_ptr();
        self.anchored.push(c);
        p
    }

    fn anchor_opt(&mut self, s: Option<&str>) -> *const c_char {
        s.map(|s| self.anchor(s)).unwrap_or(std::ptr::null())
    }

    /// Append one plan (and its nested plans, depth-first) and return
    /// its index in the pool.
    fn emit(&mut self, spec: &NodeSpec) -> usize {
        let index = self.plans.len();
        self.plans.push(empty_plan());

        let mut attrs = Vec::with_capacity(spec.attrs.len());
        for row in &spec.attrs {
            let preds: Vec<ffi::LeptrisAttrPredicate> = row
                .predicates
                .iter()
                .map(|(name, expected)| {
                    let name = self.anchor(name);
                    let expected = self.anchor(expected);
                    ffi::LeptrisAttrPredicate {
                        wire_name: name,
                        expected_value: expected,
                    }
                })
                .collect();
            let predicates = self.park_predicates(preds);
            attrs.push(ffi::LeptrisAttrPlan {
                wire_name: self.anchor(&row.name),
                kind: match row.kind {
                    AttrKind::Scalar => ffi::LEPTRIS_PLAN_KIND_SCALAR,
                    AttrKind::Collection => ffi::LEPTRIS_PLAN_KIND_COLLECTION,
                    AttrKind::Callback => ffi::LEPTRIS_PLAN_KIND_CALLBACK,
                },
                type_tag: row.type_tag,
                predicate_count: row.predicates.len() as u16,
                pad_pred: 0,
                predicates,
                ns_form: row.ns.form(),
                pad_ns: 0,
                ns_uri: self.anchor_opt(row.ns.uri()),
                ns_prefix: self.anchor_opt(row.ns.prefix()),
            });
        }

        let mut kids = Vec::with_capacity(spec.children.len());
        for row in &spec.children {
            let kind = row.child.kind();
            let nested = match &row.child {
                Child::Nested(spec) => Some(spec),
                Child::Wildcard(Some(spec)) => Some(spec.as_ref()),
                _ => None,
            };
            let child_plan_index = match nested {
                Some(spec) => self.emit(spec) as i32,
                None => -1,
            };
            let preds: Vec<ffi::LeptrisAttrPredicate> = row
                .predicates
                .iter()
                .map(|(name, expected)| {
                    let name = self.anchor(name);
                    let expected = self.anchor(expected);
                    ffi::LeptrisAttrPredicate {
                        wire_name: name,
                        expected_value: expected,
                    }
                })
                .collect();
            let predicates = self.park_predicates(preds);
            // A CONTENT row carries no wire name; every other row binds
            // by the name it was declared with.
            let wire_name = if kind == ffi::LEPTRIS_PLAN_KIND_CONTENT {
                std::ptr::null()
            } else {
                self.anchor(&row.name)
            };
            // A wildcard row with no form set is the catch-all ANY
            // default: the engine reads pad0 as "the form WAS set".
            let (ns_form, pad0) = match &row.child {
                Child::Wildcard(_) if row.ns == Ns::None => (ffi::LEPTRIS_PLAN_NS_ANY, 0),
                child => (row.ns.form(), u8::from(matches!(child, Child::Wildcard(_)))),
            };
            kids.push(ffi::LeptrisChildPlan {
                wire_name,
                kind,
                type_tag: row.type_tag,
                child_plan_index,
                ns_form,
                pad0,
                ns_uri: self.anchor_opt(row.ns.uri()),
                predicate_count: row.predicates.len() as u16,
                pad_pred: 0,
                predicates,
                ns_prefix: self.anchor_opt(row.ns.prefix()),
            });
        }

        let element_name = self.anchor(&spec.name);
        let ns_uri = self.anchor_opt(spec.ns.uri());
        let ns_prefix = self.anchor_opt(spec.ns.prefix());
        let attr_slot = self.attr_rows.len();
        self.attr_rows.push(attrs);
        let child_slot = self.child_rows.len();
        self.child_rows.push(kids);

        let attr_ptr = if self.attr_rows[attr_slot].is_empty() {
            std::ptr::null()
        } else {
            self.attr_rows[attr_slot].as_ptr()
        };
        let child_ptr = if self.child_rows[child_slot].is_empty() {
            std::ptr::null()
        } else {
            self.child_rows[child_slot].as_ptr()
        };
        self.plans[index] = ffi::LeptrisElementPlan {
            element_name,
            ns_form: spec.ns.form(),
            pad0: 0,
            ns_uri,
            attribute_count: self.attr_rows[attr_slot].len() as u32,
            child_count: self.child_rows[child_slot].len() as u32,
            attribute_plans: attr_ptr,
            child_plans: child_ptr,
            flags: spec.flags,
            pad1: 0,
            ns_prefix,
        };
        index
    }

    fn park_predicates(
        &mut self,
        preds: Vec<ffi::LeptrisAttrPredicate>,
    ) -> *const ffi::LeptrisAttrPredicate {
        self.predicate_rows.push(preds);
        self.predicate_rows
            .last()
            .map(|v| v.as_ptr())
            .unwrap_or(std::ptr::null())
    }

    /// The packed spec handed to `leptris_plan_build`. Every row array
    /// is complete by now, so their addresses are final for as long as
    /// this packer lives.
    fn spec(&self) -> ffi::LeptrisPlanSpec {
        ffi::LeptrisPlanSpec {
            abi_version: ffi::LEPTRIS_PLAN_ABI_VERSION,
            plan_count: self.plans.len() as u32,
            plans: self.plans.as_ptr(),
        }
    }
}

fn empty_plan() -> ffi::LeptrisElementPlan {
    ffi::LeptrisElementPlan {
        element_name: std::ptr::null(),
        ns_form: ffi::LEPTRIS_PLAN_NS_NONE,
        pad0: 0,
        ns_uri: std::ptr::null(),
        attribute_count: 0,
        child_count: 0,
        attribute_plans: std::ptr::null(),
        child_plans: std::ptr::null(),
        flags: 0,
        pad1: 0,
        ns_prefix: std::ptr::null(),
    }
}

#[cfg(test)]
mod tests {
    //! The layout gate: this crate's `#[repr(C)]` mirror against the
    //! LOADED engine's own row-size introspection (the #1490 size
    //! discipline — a smaller binding row shifts every row after the
    //! first). `tests/descriptor_abi.rs` is the same gate for the
    //! `leptris-descriptor` crate's mirror; both must hold.

    use super::*;

    #[test]
    fn plan_rows_match_engine_introspection() {
        unsafe {
            assert_eq!(
                ffi::leptris_plan_spec_struct_size(),
                size_of::<ffi::LeptrisPlanSpec>()
            );
            assert_eq!(
                ffi::leptris_plan_element_row_size(),
                size_of::<ffi::LeptrisElementPlan>()
            );
            assert_eq!(
                ffi::leptris_plan_child_row_size(),
                size_of::<ffi::LeptrisChildPlan>()
            );
            assert_eq!(
                ffi::leptris_plan_attr_row_size(),
                size_of::<ffi::LeptrisAttrPlan>()
            );
            assert_eq!(
                ffi::leptris_plan_predicate_row_size(),
                size_of::<ffi::LeptrisAttrPredicate>()
            );
            assert_eq!(
                ffi::leptris_plan_abi_version(),
                ffi::LEPTRIS_PLAN_ABI_VERSION
            );
        }
    }
}
