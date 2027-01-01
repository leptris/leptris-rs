//! Idiomatic Rust bindings for [libleptris](https://github.com/leptris/leptris),
//! a pure-C99 XML 1.0 parser with an XPath 1.0 engine and SAX front end.
//!
//! ```no_run
//! use leptris::Document;
//!
//! let doc = Document::parse(b"<root><a id='1'>hello</a></root>").unwrap();
//! let root = doc.root().unwrap();
//! assert_eq!(root.name(), "root");
//!
//! let hits = doc.xpath("//a").unwrap();
//! assert_eq!(hits.len(), 1);
//! assert_eq!(hits.element(0).unwrap().text(), Some("hello"));
//! ```
//!
//! HTML parses through the same DOM — [`Document::parse_html`] rides
//! the WHATWG-conformant engine, [`Document::parse_html4`] the
//! libxml2/Nokogiri compatibility lane:
//!
//! ```no_run
//! use leptris::Document;
//!
//! let doc = Document::parse_html(b"<ul><li>one<li>two</ul>").unwrap();
//! assert_eq!(doc.xpath("//li").unwrap().len(), 2);
//! ```
//!
//! The C library is resolved at link time: set `LEPTRIS_LIB_PATH`
//! (see `build.rs`) or install libleptris on the library path.

mod ffi;

mod guards;

// rs#151: the validation / transform / diff / descriptor faces the
// ruby, python and wasm bindings already serve — XSD, Schematron,
// XSLT (1.0 through 3.0), XQuery, tree diff and the descriptor plan.
pub mod diff;
pub mod plan;
pub mod schematron;
pub mod writer;
pub mod xquery;
pub mod xsd;
pub mod xslt;
pub mod xslt30;

pub use writer::{XmlWriter, XmlWriterOptions};

// #1900: the wasm-bindgen face (wasm32 + `wasm` feature only —
// native targets keep the dynamic-link Document API).
#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
pub mod wasmface;

// #1900: the C shim's malloc/free/realloc route through THESE
// wrappers over std::alloc. Two growing allocators in one module
// (rustc's dlmalloc + any C-side bump) corrupt each other — both
// start at __heap_base — so the C side must share the rust allocator.
// Crate-defined wrappers (not direct __rust_alloc externs): extern
// references from C objects never pull std's allocator archive
// member, but these functions are Rust code, so std::alloc links.
#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
#[no_mangle]
pub extern "C" fn leptris_rust_alloc(size: usize, align: usize) -> *mut u8 {
    unsafe {
        std::alloc::alloc(std::alloc::Layout::from_size_align(size, align).unwrap_unchecked())
    }
}

#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
#[no_mangle]
pub extern "C" fn leptris_rust_dealloc(ptr: *mut u8, size: usize, align: usize) {
    unsafe {
        std::alloc::dealloc(
            ptr,
            std::alloc::Layout::from_size_align(size, align).unwrap_unchecked(),
        )
    }
}

#[cfg(all(target_arch = "wasm32", feature = "wasm"))]
#[no_mangle]
pub extern "C" fn leptris_rust_realloc(
    ptr: *mut u8,
    old_size: usize,
    align: usize,
    new_size: usize,
) -> *mut u8 {
    unsafe {
        std::alloc::realloc(
            ptr,
            std::alloc::Layout::from_size_align(old_size, align).unwrap_unchecked(),
            new_size,
        )
    }
}

use std::cell::Cell;
use std::ffi::{CStr, CString};
use std::fmt;
use std::os::raw::{c_char, c_void};

/// Error surfaced by every fallible binding call. Mirrors the
/// `LeptrisStatus` codes from the C API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Memory,
    Parse,
    Xpath,
    NullArg,
    InvalidArg,
    NotFound,
    Io,
    NotImplemented,
    Unknown(i32),
}

impl Error {
    fn from_status(status: i32) -> Error {
        match status {
            ffi::LEPTRIS_ERROR_MEMORY => Error::Memory,
            ffi::LEPTRIS_ERROR_PARSE => Error::Parse,
            ffi::LEPTRIS_ERROR_XPATH => Error::Xpath,
            ffi::LEPTRIS_ERROR_NULL_ARG => Error::NullArg,
            ffi::LEPTRIS_ERROR_INVALID_ARG => Error::InvalidArg,
            ffi::LEPTRIS_ERROR_NOT_FOUND => Error::NotFound,
            ffi::LEPTRIS_ERROR_IO => Error::Io,
            ffi::LEPTRIS_ERROR_NOT_IMPLEMENTED => Error::NotImplemented,
            other => Error::Unknown(other),
        }
    }

    /// The C error message for this status.
    pub fn message(&self) -> &'static str {
        let code = match self {
            Error::Memory => ffi::LEPTRIS_ERROR_MEMORY,
            Error::Parse => ffi::LEPTRIS_ERROR_PARSE,
            Error::Xpath => ffi::LEPTRIS_ERROR_XPATH,
            Error::NullArg => ffi::LEPTRIS_ERROR_NULL_ARG,
            Error::InvalidArg => ffi::LEPTRIS_ERROR_INVALID_ARG,
            Error::NotFound => ffi::LEPTRIS_ERROR_NOT_FOUND,
            Error::Io => ffi::LEPTRIS_ERROR_IO,
            Error::NotImplemented => ffi::LEPTRIS_ERROR_NOT_IMPLEMENTED,
            Error::Unknown(c) => *c,
        };
        unsafe {
            let msg = ffi::leptris_error_message(code);
            if msg.is_null() {
                "unknown error"
            } else {
                CStr::from_ptr(msg).to_str().unwrap_or("unknown error")
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({:?})", self.message(), self)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

unsafe fn cstr_opt(ptr: *const c_char) -> Option<&'static str> {
    if ptr.is_null() {
        None
    } else {
        Some(CStr::from_ptr(ptr).to_str().unwrap_or(""))
    }
}

/// A parsed XML document. Owns the C document; freed on drop.
pub struct Document {
    raw: *mut ffi::LeptrisDocument,
}

impl Document {
    fn from_parse_result(raw: *mut ffi::LeptrisDocument, status: i32) -> Result<Document> {
        // Recovery can return a document alongside a parse error. In either
        // failure case the engine now owns the latest diagnostic.
        if raw.is_null() || status != ffi::LEPTRIS_OK {
            INPUT_LIMIT_ERROR.set(None);
        }
        if raw.is_null() {
            return Err(Error::from_status(status));
        }
        Ok(Document { raw })
    }

    /// Parse XML from bytes. The bytes must be valid UTF-8 (XML 1.0).
    pub fn parse(xml: &[u8]) -> Result<Document> {
        let mut status: i32 = ffi::LEPTRIS_OK;
        let raw = unsafe {
            ffi::leptris_parse_string(xml.as_ptr() as *const c_char, xml.len(), &mut status)
        };
        Self::from_parse_result(raw, status)
    }

    /// Parse HTML through the WHATWG-conformant engine (rs#91; the
    /// same entry the C/Python/Ruby/JS bindings expose).
    ///
    /// Tolerant HTML parse into the standard DOM: implied end tags
    /// (`p`/`li`/`td`/`tr`/...), void elements, raw-text
    /// `<script>`/`<style>`, minimized + unquoted attribute values,
    /// case-insensitive tag/attribute names, and the HTML
    /// named-entity table. The WHATWG implied-head set lifts leading
    /// `title`/`script`/`style`/... into the synthesized head, and
    /// the document always carries the `<html><head/><body>` shape.
    /// Malformed input never fails the parse — it degrades to text;
    /// an empty input still yields the synthesized shape. The result
    /// serializes (HTML method) and queries (XPath/XSLT) like any
    /// libleptris document.
    ///
    /// The bytes must be valid UTF-8 (same contract as
    /// [`Document::parse`]).
    pub fn parse_html(html: &[u8]) -> Result<Document> {
        let mut status: i32 = ffi::LEPTRIS_OK;
        let raw = unsafe {
            ffi::leptris_parse_html_string(html.as_ptr() as *const c_char, html.len(), &mut status)
        };
        Self::from_parse_result(raw, status)
    }

    /// Parse HTML through the libxml2/Nokogiri compatibility engine:
    /// the identical tolerant tokenizer and Nokogiri document shape
    /// (`<html><body>...</body></html>` — no empty head), except
    /// leading `script`/`style` stay in `body` (title/meta/link/base
    /// still lift into the implied head) and table rows keep no
    /// implied `<tbody>`. The lane bindings that must match Nokogiri
    /// byte-for-byte pin.
    ///
    /// Memory and error contracts are identical to
    /// [`Document::parse_html`].
    pub fn parse_html4(html: &[u8]) -> Result<Document> {
        let mut status: i32 = ffi::LEPTRIS_OK;
        let raw = unsafe {
            ffi::leptris_parse_html4_string(html.as_ptr() as *const c_char, html.len(), &mut status)
        };
        Self::from_parse_result(raw, status)
    }

    /// The document element.
    pub fn root(&self) -> Option<Element<'_>> {
        let raw = unsafe { ffi::leptris_document_root(self.raw) };
        if raw.is_null() {
            None
        } else {
            Some(Element { raw, doc: self })
        }
    }

    /// Evaluate an XPath 1.0 expression against the whole document.
    pub fn xpath(&self, expr: &str) -> Result<XPathResult<'_>> {
        let c_expr = CString::new(expr).map_err(|_| Error::InvalidArg)?;
        let raw =
            unsafe { ffi::leptris_xpath_eval(self.raw, std::ptr::null_mut(), c_expr.as_ptr()) };
        if raw.is_null() {
            return Err(Error::Xpath);
        }
        Ok(XPathResult { raw, doc: self })
    }

    /// Serialize the document back to an owned XML string.
    pub fn serialize(&self) -> Result<String> {
        let raw = unsafe { ffi::leptris_document_serialize(self.raw, std::ptr::null_mut()) };
        if raw.is_null() {
            return Err(Error::Unknown(0));
        }
        let s = unsafe {
            let s = CStr::from_ptr(raw).to_string_lossy().into_owned();
            ffi::leptris_free_string(raw);
            s
        };
        Ok(s)
    }

    /// Serialize as HTML with the §16.2 HTML method (compact, no XML
    /// declaration) — the Document convenience over
    /// [`serialize_html_with_options`].
    pub fn serialize_html(&self) -> Result<String> {
        serialize_html_with_options(self, &SerializeOptions::default())
    }
}

/// Which serialization method to use (§16.2; the engine's
/// `LeptrisSerializeExtOptions.html_method`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HtmlMethod {
    /// `0` — the document default: HTML-parsed (`parse_html` /
    /// `parse_html4`) and `create_html` documents serialize as HTML;
    /// every other document serializes as XML.
    #[default]
    DocumentDefault,
    /// `1` — force the HTML method on any document (XSLT
    /// `method="html"`).
    Html,
    /// `-1` — force the XML method even on an HTML document.
    Xml,
}

impl HtmlMethod {
    fn as_c(self) -> c_int {
        match self {
            HtmlMethod::DocumentDefault => 0,
            HtmlMethod::Html => 1,
            HtmlMethod::Xml => -1,
        }
    }
}

/// Serialization options for [`serialize_with`] — the full safe wrapper
/// over the engine's frozen options plus `LeptrisSerializeExtOptions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerializeOptions {
    /// `0` = compact; `> 0` = pretty-print with N spaces.
    pub indent: i32,
    /// Include the `<?xml ...?>` declaration.
    pub xml_declaration: bool,
    /// Emit `<a></a>` for empty elements instead of `<a/>` (leptris#882;
    /// XML method only — HTML void elements keep their HTML shapes).
    pub expand_empty: bool,
    /// Serialization method control (see [`HtmlMethod`]).
    pub html_method: HtmlMethod,
    /// `true` = the HTML-method layout nests with the indent machinery
    /// (libxml2 `htmlNodeDumpFormatOutput` format=1, leptris#1635):
    /// leads before block children and close tags, mixed content follows
    /// the actual text children, raw text stays verbatim. `false` = the
    /// §16.2 newline-only shape. Meaningful only with
    /// `html_method = HtmlMethod::Html` and `indent > 0`.
    pub indent_html: bool,
}

impl Default for SerializeOptions {
    fn default() -> Self {
        SerializeOptions {
            indent: 0,
            xml_declaration: false,
            expand_empty: false,
            html_method: HtmlMethod::DocumentDefault,
            indent_html: false,
        }
    }
}

/// Serialize with the full option struct — indent, declaration,
/// expand-empty, and the HTML-method knobs (`html_method` /
/// `indent_html`).
///
/// The ext struct is size-aware (leptris#644): every field defaults
/// to zero, so only the knobs the caller sets ride through.
pub fn serialize_with(doc: &Document, options: &SerializeOptions) -> Result<String> {
    let encoding = b"UTF-8\0";
    let opts = ffi::LeptrisSerializeOptionsFull {
        indent: options.indent as c_int,
        xml_declaration: options.xml_declaration as std::os::raw::c_int,
        encoding: encoding.as_ptr() as *const c_char,
    };
    let ext = ffi::LeptrisSerializeExtOptions {
        indent_text: 0,
        indent_unit: std::ptr::null(),
        expand_empty: options.expand_empty as std::os::raw::c_int,
        html_method: options.html_method.as_c(),
        indent_html: options.indent_html as std::os::raw::c_int,
    };
    let raw = unsafe {
        ffi::leptris_document_serialize_ext_sized(
            doc.raw,
            &opts,
            &ext,
            std::mem::size_of::<ffi::LeptrisSerializeExtOptions>(),
        )
    };
    if raw.is_null() {
        return Err(Error::Unknown(0));
    }
    let s = unsafe {
        let s = CStr::from_ptr(raw).to_string_lossy().into_owned();
        ffi::leptris_free_string(raw);
        s
    };
    Ok(s)
}

/// Serialize with options: indent, declaration, and the
/// expand-empty knob (leptris#882 — `<a></a>` instead of `<a/>`,
/// the shape the moxml conformance dataset pins).
///
/// A convenience over [`serialize_with`] with the HTML-method knobs at
/// their document defaults.
pub fn serialize_with_options(
    doc: &Document,
    indent: i32,
    xml_declaration: bool,
    expand_empty: bool,
) -> Result<String> {
    serialize_with(
        doc,
        &SerializeOptions {
            indent,
            xml_declaration,
            expand_empty,
            ..SerializeOptions::default()
        },
    )
}

/// Serialize ANY document with the §16.2 HTML method — void elements
/// unclosed, raw-text `script`/`style`, HTML attribute escaping — the
/// safe wrapper over the engine's `leptris_document_serialize_html`
/// entry (#126).
///
/// `indent` 0 = compact, >0 = pretty-print with N spaces;
/// `expand_empty` is honored where the HTML method supports it (void
/// elements keep their HTML shape either way). For the HTML-specific
/// `indent_html` layout knob use [`serialize_html_with_options`].
pub fn serialize_html(
    doc: &Document,
    indent: i32,
    xml_declaration: bool,
    expand_empty: bool,
) -> Result<String> {
    serialize_html_with_options(
        doc,
        &SerializeOptions {
            indent,
            xml_declaration,
            expand_empty,
            ..SerializeOptions::default()
        },
    )
}

/// Serialize with the §16.2 HTML method and the full [`SerializeOptions`]
/// surface: `indent`, `xml_declaration`, `expand_empty` and the
/// HTML-specific `indent_html` nesting knob. The `html_method` field is
/// forced to [`HtmlMethod::Html`] — this works on any document,
/// HTML-parsed or not (#126).
pub fn serialize_html_with_options(doc: &Document, options: &SerializeOptions) -> Result<String> {
    serialize_with(
        doc,
        &SerializeOptions {
            html_method: HtmlMethod::Html,
            ..options.clone()
        },
    )
}

/// Canonical XML version for [`c14n_canonicalize`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum C14NVersion {
    /// Canonical XML 1.0.
    V10,
    /// Canonical XML 1.1.
    V11,
}

impl C14NVersion {
    fn as_c(self) -> c_int {
        match self {
            C14NVersion::V10 => 0,
            C14NVersion::V11 => 1,
        }
    }
}

/// Canonicalization mode for [`c14n_canonicalize_ex`] and
/// [`c14n_canonicalize_nodeset`] (the engine's `LeptrisC14NMode`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum C14NMode {
    /// Canonical XML 1.0/1.1: every in-scope namespace declaration
    /// renders.
    Canonical,
    /// Exclusive Canonical XML (REC xml-exc-c14n): a namespace
    /// declaration renders only when visibly utilized by the
    /// canonicalized element/attributes or named in the
    /// InclusiveNamespaces PrefixList.
    Exclusive,
}

impl C14NMode {
    fn as_c(self) -> ffi::LeptrisC14NMode {
        match self {
            C14NMode::Canonical => ffi::LEPTRIS_C14N_MODE_CANONICAL,
            C14NMode::Exclusive => ffi::LEPTRIS_C14N_MODE_EXCLUSIVE,
        }
    }
}

/// The engine's `inclusive_ns_prefixes` argument: `None` (a NULL
/// pointer) for an empty list, else a NULL-terminated array of
/// NUL-terminated prefix strings. The `CString`s and the pointer array
/// live in the returned tuple; the pointers stay valid while they do.
fn c14n_prefix_list(
    inclusive_ns_prefixes: &[&str],
) -> Result<Option<(Vec<CString>, Vec<*const c_char>)>> {
    if inclusive_ns_prefixes.is_empty() {
        return Ok(None);
    }
    let strings = inclusive_ns_prefixes
        .iter()
        .map(|prefix| CString::new(*prefix).map_err(|_| Error::InvalidArg))
        .collect::<Result<Vec<CString>>>()?;
    let mut ptrs: Vec<*const c_char> = strings.iter().map(|s| s.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    Ok(Some((strings, ptrs)))
}

/// Turn a C14N result pointer into an owned `String`, freeing the
/// engine string. A NULL result is an engine error.
fn c14n_result(raw: *mut c_char) -> Result<String> {
    if raw.is_null() {
        return Err(Error::Unknown(0));
    }
    let s = unsafe {
        let s = CStr::from_ptr(raw).to_string_lossy().into_owned();
        ffi::leptris_free_string(raw);
        s
    };
    Ok(s)
}

/// Canonicalize the document (C14N 1.0/1.1, comments stripped): the
/// engine's canonical form — sorted attributes, long-form empties,
/// expanded references — the shape the moxml conformance dataset's
/// c14n family pins.
pub fn c14n_canonicalize(doc: &Document, version: C14NVersion) -> Result<String> {
    let raw = unsafe { ffi::leptris_c14n_canonicalize(doc.raw, version.as_c(), 0) };
    c14n_result(raw)
}

/// Canonicalize the document (C14N 1.0/1.1) with an explicit comment
/// policy (`leptris_c14n_canonicalize_ex`): `with_comments = true`
/// preserves comment nodes, `false` strips them (the
/// [`c14n_canonicalize`] shape).
pub fn c14n_canonicalize_with_comments(
    doc: &Document,
    version: C14NVersion,
    with_comments: bool,
) -> Result<String> {
    c14n_canonicalize_ex(doc, version, C14NMode::Canonical, &[], with_comments)
}

/// Canonicalize the document (C14N 1.0/1.1) with an explicit
/// [`C14NMode`], InclusiveNamespaces PrefixList, and comment policy
/// (`leptris_c14n_canonicalize_ex`, leptris#183/#2499).
///
/// `mode = C14NMode::Canonical` is standard Canonical XML (every
/// in-scope namespace declaration renders); `C14NMode::Exclusive` is
/// Exclusive Canonical XML (REC xml-exc-c14n: declarations render
/// when visibly utilized or named in the PrefixList).
///
/// `inclusive_ns_prefixes` is the InclusiveNamespaces PrefixList:
/// `#default` names the default namespace, bare prefixes name their
/// prefix, tokens not in scope are no-ops, and each entry may hold a
/// whitespace-separated NMTOKENS list (REC §4). An empty slice passes
/// NULL (no PrefixList).
///
/// `with_comments = true` preserves comment nodes, `false` strips
/// them (the [`c14n_canonicalize`] shape).
pub fn c14n_canonicalize_ex(
    doc: &Document,
    version: C14NVersion,
    mode: C14NMode,
    inclusive_ns_prefixes: &[&str],
    with_comments: bool,
) -> Result<String> {
    let prefix_storage = c14n_prefix_list(inclusive_ns_prefixes)?;
    let prefixes_ptr = prefix_storage
        .as_ref()
        .map_or(std::ptr::null(), |(_, ptrs)| ptrs.as_ptr());
    let raw = unsafe {
        ffi::leptris_c14n_canonicalize_ex(
            doc.raw,
            version.as_c(),
            mode.as_c(),
            prefixes_ptr,
            if with_comments { 1 } else { 0 },
        )
    };
    c14n_result(raw)
}

/// Node kind reported to a [`c14n_canonicalize_nodeset`] visibility
/// filter (the engine's `LeptrisC14nNodeKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum C14nNodeKind {
    /// An element node.
    Element,
    /// An attribute node.
    Attribute,
    /// A text or CDATA node.
    Text,
    /// A comment node.
    Comment,
    /// A processing instruction node.
    Pi,
    /// An in-scope namespace node; [`C14nNode::namespace_prefix`] is
    /// `None` for the default namespace.
    Namespace,
}

impl C14nNodeKind {
    fn from_c(kind: ffi::LeptrisC14nNodeKind) -> Option<C14nNodeKind> {
        match kind {
            ffi::LEPTRIS_C14N_NODE_ELEMENT => Some(C14nNodeKind::Element),
            ffi::LEPTRIS_C14N_NODE_ATTRIBUTE => Some(C14nNodeKind::Attribute),
            ffi::LEPTRIS_C14N_NODE_TEXT => Some(C14nNodeKind::Text),
            ffi::LEPTRIS_C14N_NODE_COMMENT => Some(C14nNodeKind::Comment),
            ffi::LEPTRIS_C14N_NODE_PI => Some(C14nNodeKind::Pi),
            ffi::LEPTRIS_C14N_NODE_NAMESPACE => Some(C14nNodeKind::Namespace),
            _ => None,
        }
    }
}

/// One node presented to a [`c14n_canonicalize_nodeset`] visibility
/// filter. The node is valid only for the filter call that received
/// it: the lifetime is chosen per call, so a filter cannot retain it.
#[derive(Clone, Copy)]
pub struct C14nNode<'doc> {
    kind: C14nNodeKind,
    raw: *const c_void,
    prefix: Option<&'doc str>,
    doc: &'doc Document,
}

impl<'doc> C14nNode<'doc> {
    /// The node's kind.
    pub fn kind(&self) -> C14nNodeKind {
        self.kind
    }

    /// The callback's `namespace_prefix` argument: the qualified-name
    /// prefix for [`C14nNodeKind::Element`] and
    /// [`C14nNodeKind::Attribute`], the namespace-node prefix for
    /// [`C14nNodeKind::Namespace`] (`None` for the default namespace),
    /// and `None` for the other kinds.
    pub fn namespace_prefix(&self) -> Option<&'doc str> {
        self.prefix
    }

    /// The node handle for every kind except
    /// [`C14nNodeKind::Attribute`] (whose handle is an attribute, not a
    /// node). For [`C14nNodeKind::Namespace`] this is the owning
    /// element's node handle.
    pub fn node(&self) -> Option<Node<'doc>> {
        match self.kind {
            C14nNodeKind::Attribute => None,
            C14nNodeKind::Element
            | C14nNodeKind::Text
            | C14nNodeKind::Comment
            | C14nNodeKind::Pi
            | C14nNodeKind::Namespace => Some(Node {
                raw: self.raw as ffi::LeptrisNodeRef,
                doc: self.doc,
            }),
        }
    }

    /// The element for [`C14nNodeKind::Element`] and the owning element
    /// for [`C14nNodeKind::Namespace`]; `None` for every other kind.
    pub fn element(&self) -> Option<Element<'doc>> {
        match self.kind {
            C14nNodeKind::Element | C14nNodeKind::Namespace => {
                let raw = unsafe { ffi::leptris_node_as_element(self.raw as ffi::LeptrisNodeRef) };
                if raw.is_null() {
                    None
                } else {
                    Some(Element { raw, doc: self.doc })
                }
            }
            _ => None,
        }
    }

    /// The attribute's qualified name as written (`a:x` / `x`) for
    /// [`C14nNodeKind::Attribute`]; `None` for every other kind.
    pub fn attribute_name(&self) -> Option<&'doc str> {
        if self.kind != C14nNodeKind::Attribute {
            return None;
        }
        unsafe {
            cstr_opt(ffi::leptris_attribute_get_name(
                self.raw as *mut ffi::LeptrisAttribute,
            ))
        }
    }

    /// The attribute's prefix for [`C14nNodeKind::Attribute`]; `None`
    /// for every other kind (or an unprefixed attribute).
    pub fn attribute_prefix(&self) -> Option<&'doc str> {
        if self.kind != C14nNodeKind::Attribute {
            return None;
        }
        unsafe {
            cstr_opt(ffi::leptris_attribute_prefix(
                self.raw as *mut ffi::LeptrisAttribute,
            ))
        }
    }

    /// The attribute's resolved namespace URI for
    /// [`C14nNodeKind::Attribute`]; `None` for every other kind (or a
    /// no-namespace attribute).
    pub fn attribute_namespace_uri(&self) -> Option<&'doc str> {
        if self.kind != C14nNodeKind::Attribute {
            return None;
        }
        unsafe {
            cstr_opt(ffi::leptris_attribute_namespace_uri(
                self.raw as *mut ffi::LeptrisAttribute,
            ))
        }
    }
}

/// Callback context for [`c14n_canonicalize_nodeset`]: the caller's
/// filter plus the document it may inspect. `user_data` in the C
/// trampoline points at one of these for the duration of the call.
struct C14nFilterCtx<'f, 'doc> {
    filter: &'f mut dyn for<'a> FnMut(C14nNode<'a>) -> bool,
    doc: &'doc Document,
}

/// The `extern "C"` trampoline handed to the engine: rebuilds the
/// [`C14nNode`] view and calls the Rust filter. A panic in the filter
/// is caught here and treated as `false` (the node is excluded) — it
/// never unwinds across the C boundary.
unsafe extern "C" fn c14n_filter_trampoline(
    kind: ffi::LeptrisC14nNodeKind,
    node: *const c_void,
    namespace_prefix: *const c_char,
    user_data: *mut c_void,
) -> c_int {
    let ctx = &mut *(user_data as *mut C14nFilterCtx<'_, '_>);
    let Some(kind) = C14nNodeKind::from_c(kind) else {
        // A kind this binding does not know (a newer engine): keep the
        // node rather than silently dropping content.
        return 1;
    };
    let prefix = if namespace_prefix.is_null() {
        None
    } else {
        CStr::from_ptr(namespace_prefix).to_str().ok()
    };
    let doc: &Document = ctx.doc;
    let c14n_node = C14nNode {
        kind,
        raw: node,
        prefix,
        doc,
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (ctx.filter)(c14n_node))) {
        Ok(true) => 1,
        Ok(false) | Err(_) => 0,
    }
}

/// Canonicalize a document subset selected by a visibility filter
/// (`leptris_c14n_canonicalize_nodeset`, leptris#2499).
///
/// `filter` is called for every node the canonicalizer considers —
/// elements, attributes, text/CDATA, comments, processing
/// instructions, and in-scope namespace nodes — and returns `true` to
/// include the node in the document subset. `None` selects the whole
/// document (the engine's NULL callback, equivalent to
/// [`c14n_canonicalize_ex`]).
///
/// Elements outside the subset emit no markup, but their visible
/// descendants still render as orphan/apex nodes: the nearest output
/// ancestor carries the exclusive namespace state, so a caller-side
/// predicate over the callback reproduces the W3C selection idiom
/// `(//. | //@* | //namespace::*)[predicate]`. Returning `false` for a
/// namespace node omits that declaration; descendants keep the
/// previous output binding.
///
/// A filter that panics is caught and treated as returning `false`
/// (the node is excluded); the panic never crosses the C boundary.
///
/// Exclusive mode only (REC xml-exc-c14n): `C14NMode::Canonical`
/// returns [`Error::InvalidArg`]. The InclusiveNamespaces PrefixList
/// semantics match [`c14n_canonicalize_ex`]. Node-set subsets that
/// select namespace nodes without their owner elements are not
/// supported (REC xml-exc-c14n §3.1 constrained implementation).
pub fn c14n_canonicalize_nodeset(
    doc: &Document,
    version: C14NVersion,
    mode: C14NMode,
    inclusive_ns_prefixes: &[&str],
    with_comments: bool,
    filter: Option<&mut dyn FnMut(C14nNode<'_>) -> bool>,
) -> Result<String> {
    if mode != C14NMode::Exclusive {
        return Err(Error::InvalidArg);
    }
    let prefix_storage = c14n_prefix_list(inclusive_ns_prefixes)?;
    let prefixes_ptr = prefix_storage
        .as_ref()
        .map_or(std::ptr::null(), |(_, ptrs)| ptrs.as_ptr());
    let mut ctx = filter.map(|filter| C14nFilterCtx { filter, doc });
    let (visible, user_data): (ffi::LeptrisC14nNodeFilterFn, *mut c_void) = match ctx.as_mut() {
        Some(ctx) => (
            Some(c14n_filter_trampoline),
            ctx as *mut C14nFilterCtx<'_, '_> as *mut c_void,
        ),
        None => (None, std::ptr::null_mut()),
    };
    let raw = unsafe {
        ffi::leptris_c14n_canonicalize_nodeset(
            doc.raw,
            version.as_c(),
            mode.as_c(),
            prefixes_ptr,
            if with_comments { 1 } else { 0 },
            visible,
            user_data,
        )
    };
    c14n_result(raw)
}

impl Drop for Document {
    fn drop(&mut self) {
        unsafe { ffi::leptris_document_free(self.raw) };
    }
}

/// An element, borrowed from its document for its whole lifetime.
#[derive(Clone, Copy)]
pub struct Element<'doc> {
    raw: *mut ffi::LeptrisElement,
    doc: &'doc Document,
}

impl<'a, 'b> PartialEq<Element<'b>> for Element<'a> {
    /// Handle identity: two `Element`s are equal when they wrap the
    /// same engine element.
    fn eq(&self, other: &Element<'b>) -> bool {
        std::ptr::eq(self.raw, other.raw)
    }
}

impl Eq for Element<'_> {}

impl<'doc> Element<'doc> {
    /// Apply a [`leptris_descriptor::safe::Descriptor`] to this subtree.
    /// The element borrows its owning document for the call. The returned
    /// walk owns its data and can outlive both the document and the plan.
    ///
    /// ```
    /// use leptris::Document;
    /// use leptris_descriptor::safe::NodeSpec;
    /// let plan = NodeSpec::new("r").scalar("name", 1).build().unwrap();
    /// let doc = Document::parse(b"<r><name>A</name></r>").unwrap();
    /// let walk = doc.root().unwrap().walk_descriptor(&plan).unwrap();
    /// drop(doc);
    /// drop(plan);
    /// assert_eq!(walk.at(0).unwrap().string(), Some("A"));
    /// ```
    ///
    /// The walk must start while the document is alive.
    ///
    /// ```compile_fail,E0505
    /// use leptris::Document;
    /// use leptris_descriptor::safe::NodeSpec;
    /// let plan = NodeSpec::new("r").build().unwrap();
    /// let doc = Document::parse(b"<r/>").unwrap();
    /// let root = doc.root().unwrap();
    /// drop(doc);
    /// root.walk_descriptor(&plan).unwrap();
    /// ```
    ///
    /// Safe callers cannot extract the native handles for later use.
    ///
    /// ```compile_fail,E0599
    /// use leptris::Document;
    /// let doc = Document::parse(b"<r/>").unwrap();
    /// let handles = doc.root().unwrap().with_descriptor_handles(|d, e| (d, e));
    /// drop(doc);
    /// let (document, element) = handles;
    /// ```
    pub fn walk_descriptor(
        &self,
        descriptor: &leptris_descriptor::safe::Descriptor,
    ) -> std::result::Result<leptris_descriptor::safe::Walk, i32> {
        descriptor.walk(self.doc.raw.cast(), self.raw.cast())
    }

    /// The element's name.
    pub fn name(&self) -> &'doc str {
        unsafe { cstr_opt(ffi::leptris_element_name(self.raw)).unwrap_or("") }
    }

    /// The element's text content (direct text children).
    pub fn text(&self) -> Option<&'doc str> {
        unsafe { cstr_opt(ffi::leptris_element_text(self.raw)) }
    }

    /// Number of child elements.
    pub fn child_count(&self) -> usize {
        unsafe { ffi::leptris_element_child_count(self.raw) }
    }

    /// First child element with the given name, if any.
    pub fn child(&self, name: &str) -> Option<Element<'doc>> {
        let c_name = CString::new(name).ok()?;
        let raw = unsafe { ffi::leptris_element_first_child(self.raw, c_name.as_ptr()) };
        if raw.is_null() {
            None
        } else {
            Some(Element { raw, doc: self.doc })
        }
    }

    /// First child element of any name.
    pub fn first_child(&self) -> Option<Element<'doc>> {
        let raw = unsafe { ffi::leptris_element_first_child_any(self.raw) };
        if raw.is_null() {
            None
        } else {
            Some(Element { raw, doc: self.doc })
        }
    }

    /// Next sibling element of any name.
    pub fn next_sibling(&self) -> Option<Element<'doc>> {
        let raw = unsafe { ffi::leptris_element_next_sibling_any(self.raw) };
        if raw.is_null() {
            None
        } else {
            Some(Element { raw, doc: self.doc })
        }
    }

    /// Iterate this element's child elements.
    pub fn children(&self) -> ElementChildren<'doc> {
        ElementChildren {
            next: self.first_child(),
        }
    }

    /// Iterate this element's attributes as (name, value) pairs.
    pub fn attributes(&self) -> Attributes<'doc> {
        Attributes {
            elem: *self,
            next: unsafe {
                let first = ffi::leptris_element_first_attribute(self.raw);
                if first.is_null() {
                    None
                } else {
                    Some(first)
                }
            },
        }
    }

    /// Look up one attribute value by name.
    pub fn attribute(&self, name: &str) -> Option<&'doc str> {
        self.attributes().find(|(n, _)| *n == name).map(|(_, v)| v)
    }
}

/// Iterator over child elements.
pub struct ElementChildren<'doc> {
    next: Option<Element<'doc>>,
}

impl<'doc> Iterator for ElementChildren<'doc> {
    type Item = Element<'doc>;

    fn next(&mut self) -> Option<Element<'doc>> {
        let cur = self.next?;
        self.next = cur.next_sibling();
        Some(cur)
    }
}

/// Iterator over an element's attributes.
pub struct Attributes<'doc> {
    elem: Element<'doc>,
    next: Option<*mut ffi::LeptrisAttribute>,
}

impl<'doc> Iterator for Attributes<'doc> {
    type Item = (&'doc str, &'doc str);

    fn next(&mut self) -> Option<Self::Item> {
        let attr = self.next?;
        unsafe {
            let name = cstr_opt(ffi::leptris_attribute_get_name(attr))?;
            let value = cstr_opt(ffi::leptris_attribute_get_value(self.elem.raw, attr))?;
            self.next = {
                let n = ffi::leptris_attribute_next(attr);
                if n.is_null() {
                    None
                } else {
                    Some(n)
                }
            };
            Some((name, value))
        }
    }
}

/// The XPath node kind reported by [`XPathResult::kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XPathNodeKind {
    Element,
    Attribute,
    Text,
    Other,
}

/// A live XPath result, borrowed from its document; freed on drop.
pub struct XPathResult<'doc> {
    raw: *mut ffi::LeptrisXPathResult,
    doc: &'doc Document,
}

impl<'doc> XPathResult<'doc> {
    /// Number of nodes in the result (nodesets only).
    pub fn len(&self) -> usize {
        unsafe { ffi::leptris_xpath_result_count(self.raw) }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The element at `index` (elements only; other kinds are skipped
    /// by the C API and yield `None`).
    pub fn element(&self, index: usize) -> Option<Element<'doc>> {
        let raw = unsafe { ffi::leptris_xpath_result_get(self.raw, index) };
        if raw.is_null() {
            None
        } else {
            Some(Element { raw, doc: self.doc })
        }
    }

    /// The kind of the node at `index` (mixed nodesets).
    pub fn kind(&self, index: usize) -> XPathNodeKind {
        match unsafe { ffi::leptris_xpath_result_node_kind(self.raw, index) } {
            ffi::LEPTRIS_XPATH_NODE_ELEMENT => XPathNodeKind::Element,
            ffi::LEPTRIS_XPATH_NODE_ATTRIBUTE => XPathNodeKind::Attribute,
            ffi::LEPTRIS_XPATH_NODE_TEXT => XPathNodeKind::Text,
            _ => XPathNodeKind::Other,
        }
    }

    /// The name of the node at `index` (elements and attributes).
    pub fn node_name(&self, index: usize) -> Option<&'doc str> {
        unsafe { cstr_opt(ffi::leptris_xpath_result_node_name(self.raw, index)) }
    }

    /// The string value of the node at `index` (text, comment, CDATA,
    /// attributes).
    pub fn node_value(&self, index: usize) -> Option<&'doc str> {
        unsafe { cstr_opt(ffi::leptris_xpath_result_node_value(self.raw, index)) }
    }

    /// Numeric result value.
    pub fn number(&self) -> f64 {
        unsafe { ffi::leptris_xpath_result_number(self.raw) }
    }
}

/// String result value (owned copy): the engine's string form of the
/// result. `ToString::to_string` comes from this `Display` impl, so
/// `result.to_string()` keeps its old meaning.
impl fmt::Display for XPathResult<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        unsafe {
            let raw = ffi::leptris_xpath_result_string(self.raw);
            if raw.is_null() {
                return Ok(());
            }
            let s = CStr::from_ptr(raw).to_string_lossy();
            let written = f.write_str(&s);
            ffi::leptris_free_string(raw);
            written
        }
    }
}

impl Drop for XPathResult<'_> {
    fn drop(&mut self) {
        unsafe { ffi::leptris_xpath_result_free(self.raw) };
    }
}

pub mod sax {
    //! Event-driven parsing with closures — a Rust-flavored veneer
    //! over `leptris_sax_parse`.

    use super::ffi;
    use std::ffi::CStr;
    use std::os::raw::{c_char, c_int};

    /// A SAX start/end-document callback.
    pub type DocumentCallback<'a> = Box<dyn FnMut() + 'a>;
    /// A SAX start-element callback: local name and the element's
    /// attributes as `(name, value)` pairs.
    pub type StartElementCallback<'a> = Box<dyn FnMut(&str, &[(String, String)]) + 'a>;
    /// A SAX callback receiving one string: end element, characters,
    /// comment, CDATA and end prefix mapping.
    pub type StrCallback<'a> = Box<dyn FnMut(&str) + 'a>;
    /// A SAX callback receiving two strings: processing instruction
    /// (target, data) and start prefix mapping (prefix, uri).
    pub type StrPairCallback<'a> = Box<dyn FnMut(&str, &str) + 'a>;
    /// The SAX error callback: message, line and column.
    pub type ErrorCallback<'a> = Box<dyn FnMut(&str, i32, i32) + 'a>;

    /// Callbacks for SAX events; every field is optional. The
    /// lifetime lets closures borrow local state for the duration of
    /// the parse.
    #[derive(Default)]
    pub struct Handler<'a> {
        pub start_document: Option<DocumentCallback<'a>>,
        pub end_document: Option<DocumentCallback<'a>>,
        pub start_element: Option<StartElementCallback<'a>>,
        pub end_element: Option<StrCallback<'a>>,
        pub characters: Option<StrCallback<'a>>,
        pub comment: Option<StrCallback<'a>>,
        pub cdata: Option<StrCallback<'a>>,
        pub processing_instruction: Option<StrPairCallback<'a>>,
        pub start_prefix_mapping: Option<StrPairCallback<'a>>,
        pub end_prefix_mapping: Option<StrCallback<'a>>,
        pub error: Option<ErrorCallback<'a>>,
    }

    /* Trampolines: user_data is a *mut Handler. */
    unsafe fn ud<'h>(data: *mut core::ffi::c_void) -> &'h mut Handler<'h> {
        &mut *(data as *mut Handler)
    }
    fn s<'a>(p: *const c_char) -> &'a str {
        if p.is_null() {
            ""
        } else {
            unsafe { CStr::from_ptr(p).to_str().unwrap_or("") }
        }
    }

    unsafe extern "C" fn tr_start_document(data: *mut core::ffi::c_void) {
        if let Some(f) = ud(data).start_document.as_mut() {
            f()
        }
    }
    unsafe extern "C" fn tr_end_document(data: *mut core::ffi::c_void) {
        if let Some(f) = ud(data).end_document.as_mut() {
            f()
        }
    }
    unsafe extern "C" fn tr_start_element(
        data: *mut core::ffi::c_void,
        name: *const c_char,
        attrs: *const *const c_char,
    ) {
        let mut pairs = Vec::new();
        let mut p = attrs;
        while !(*p).is_null() {
            let k = CStr::from_ptr(*p).to_string_lossy().into_owned();
            let v = CStr::from_ptr(*p.add(1)).to_string_lossy().into_owned();
            pairs.push((k, v));
            p = p.add(2);
        }
        if let Some(f) = ud(data).start_element.as_mut() {
            f(s(name), &pairs)
        }
    }
    unsafe extern "C" fn tr_end_element(data: *mut core::ffi::c_void, name: *const c_char) {
        if let Some(f) = ud(data).end_element.as_mut() {
            f(s(name))
        }
    }
    unsafe extern "C" fn tr_characters(
        data: *mut core::ffi::c_void,
        text: *const c_char,
        len: usize,
    ) {
        if let Some(f) = ud(data).characters.as_mut() {
            let slice = std::slice::from_raw_parts(text as *const u8, len);
            f(&String::from_utf8_lossy(slice))
        }
    }
    unsafe extern "C" fn tr_comment(data: *mut core::ffi::c_void, comment: *const c_char) {
        if let Some(f) = ud(data).comment.as_mut() {
            f(s(comment))
        }
    }
    unsafe extern "C" fn tr_cdata(data: *mut core::ffi::c_void, cdata: *const c_char) {
        if let Some(f) = ud(data).cdata.as_mut() {
            f(s(cdata))
        }
    }
    unsafe extern "C" fn tr_pi(
        data: *mut core::ffi::c_void,
        target: *const c_char,
        d: *const c_char,
    ) {
        if let Some(f) = ud(data).processing_instruction.as_mut() {
            f(s(target), s(d))
        }
    }
    unsafe extern "C" fn tr_start_ns(
        data: *mut core::ffi::c_void,
        prefix: *const c_char,
        uri: *const c_char,
    ) {
        if let Some(f) = ud(data).start_prefix_mapping.as_mut() {
            f(s(prefix), s(uri))
        }
    }
    unsafe extern "C" fn tr_end_ns(data: *mut core::ffi::c_void, prefix: *const c_char) {
        if let Some(f) = ud(data).end_prefix_mapping.as_mut() {
            f(s(prefix))
        }
    }
    unsafe extern "C" fn tr_error(
        data: *mut core::ffi::c_void,
        message: *const c_char,
        line: c_int,
        column: c_int,
    ) {
        if let Some(f) = ud(data).error.as_mut() {
            f(s(message), line, column)
        }
    }

    /// Parse `xml` with the given callbacks. Returns `Err` on a
    /// parse failure (the `error` callback, when set, also fires).
    pub fn parse(xml: &[u8], handler: &mut Handler<'_>) -> super::Result<()> {
        let c_handler = ffi::LeptrisSAXHandler {
            start_document: if handler.start_document.is_some() {
                Some(tr_start_document)
            } else {
                None
            },
            end_document: if handler.end_document.is_some() {
                Some(tr_end_document)
            } else {
                None
            },
            start_element: if handler.start_element.is_some() {
                Some(tr_start_element)
            } else {
                None
            },
            end_element: if handler.end_element.is_some() {
                Some(tr_end_element)
            } else {
                None
            },
            characters: if handler.characters.is_some() {
                Some(tr_characters)
            } else {
                None
            },
            comment: if handler.comment.is_some() {
                Some(tr_comment)
            } else {
                None
            },
            cdata: if handler.cdata.is_some() {
                Some(tr_cdata)
            } else {
                None
            },
            processing_instruction: if handler.processing_instruction.is_some() {
                Some(tr_pi)
            } else {
                None
            },
            start_prefix_mapping: if handler.start_prefix_mapping.is_some() {
                Some(tr_start_ns)
            } else {
                None
            },
            end_prefix_mapping: if handler.end_prefix_mapping.is_some() {
                Some(tr_end_ns)
            } else {
                None
            },
            error: if handler.error.is_some() {
                Some(tr_error)
            } else {
                None
            },
        };
        let rc = unsafe {
            ffi::leptris_sax_parse(
                xml.as_ptr() as *const c_char,
                xml.len(),
                &c_handler as *const ffi::LeptrisSAXHandler as *mut ffi::LeptrisSAXHandler,
                handler as *mut Handler<'_> as *mut core::ffi::c_void,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(super::Error::Parse)
        }
    }
}

#[cfg(test)]
mod serialize_c14n_tests {
    use super::*;

    #[test]
    fn serialize_with_options_expands_empty_elements() {
        let doc = Document::parse(b"<r><a/></r>").expect("parses");
        let compact = serialize_with_options(&doc, 0, false, false).expect("compact");
        assert_eq!(compact, "<r><a/></r>");
        let expanded = serialize_with_options(&doc, 0, false, true).expect("expands");
        assert_eq!(expanded, "<r><a></a></r>");
    }

    #[test]
    fn c14n_canonicalizes_with_sorted_attributes_and_long_empties() {
        let doc = Document::parse(b"<r b=\"2\" a=\"1\"><a/></r>").expect("parses");
        let canonical = c14n_canonicalize(&doc, C14NVersion::V10).expect("c14n");
        assert_eq!(canonical, "<r a=\"1\" b=\"2\"><a></a></r>");
    }

    #[test]
    fn c14n_with_comments_preserves_or_drops_comment_nodes() {
        let doc = Document::parse(b"<r><!-- c --><a/></r>").expect("parses");
        let stripped = c14n_canonicalize(&doc, C14NVersion::V11).expect("c14n");
        assert_eq!(stripped, "<r><a></a></r>");
        let kept = c14n_canonicalize_with_comments(&doc, C14NVersion::V11, true).expect("c14n");
        assert_eq!(kept, "<r><!-- c --><a></a></r>");
    }

    /// Conformance dataset rows (schema 5, serialization + c14n
    /// families): character references inside attribute values must
    /// round-trip as re-escaped numeric references, and the canonical
    /// form must be byte-identical. Both regressed ONLY in the wasm32
    /// freestanding build while this file passed natively — the shim's
    /// *printf returned 0, so the engine's `out += sprintf(...)`
    /// emitters never advanced and the next write ate the escape.
    #[test]
    fn attr_charref_whitespace_round_trips_through_serialize() {
        let doc = Document::parse(br#"<r a="x&#10;y"/>"#).expect("parses");
        let out = serialize_with_options(&doc, 0, false, true).expect("serializes");
        assert_eq!(out, r#"<r a="x&#10;y"></r>"#);
    }

    #[test]
    fn c14n_matches_the_dataset_bytes() {
        let doc = Document::parse(br#"<r a="1" b="2"><x>  t </x></r>"#).expect("parses");
        let canonical = c14n_canonicalize(&doc, C14NVersion::V10).expect("c14n");
        assert_eq!(canonical, r#"<r a="1" b="2"><x>  t </x></r>"#);
    }
}

/* ---- native faces (leptris-rs#98): the wasmface's parse-option,
 * node-kind, namespace and mutation surfaces, natively. ---- */

use std::os::raw::c_int;

/// Parse flags for [`Document::parse_with_options`] (the engine's
/// `LeptrisParseFlags` bitset).
pub mod parse_flags {
    /// Discard whitespace-only text nodes.
    pub const DROP_WS_TEXT: u32 = 1;
    /// Apply DTD `ATTLIST` default (and `#FIXED`) attribute values.
    pub const DTDATTR: u32 = 2;
    /// Keep `&name;` references unexpanded as entity-reference nodes.
    pub const KEEP_ENTITY_REFS: u32 = 4;
    /// Admit duplicate attributes silently.
    pub const SKIP_DUP_DETECTION: u32 = 8;
    /// Skip source-position tracking.
    pub const SKIP_SOURCE_POSITIONS: u32 = 16;
    /// Structural error recovery (a failed parse yields the best-effort tree).
    pub const RECOVER: u32 = 32;
    /// Record the WHATWG §13.2.5 diagnostic stream on HTML parses.
    pub const COLLECT_HTML_ERRORS: u32 = 64;
    /// Lift the entity-expansion resource limits (trusted documents).
    pub const ALLOW_HUGE_EXPANSION: u32 = 128;
    /// Reject a DOCTYPE before the engine processes its internal subset.
    pub const REJECT_DOCTYPE: u32 = 256;
    /// Strict XML 1.0/1.1 + Namespaces well-formedness validation
    /// (`LEPTRIS_PARSE_STRICT_WF`, libleptris #2607): rejects unbound
    /// element/attribute prefixes, reserved `xml`/`xmlns` declarations,
    /// duplicate expanded-name attributes, invalid QName lexemes and
    /// illegal XML 1.0/1.1 characters with the normal parse error
    /// (message + line/column). XML 1.1 prefix undeclaration
    /// (`xmlns:p=""`) is accepted; XML 1.0 also rejects it. Engines
    /// without the flag (before libleptris 1.10.33) ignore the bit.
    pub const STRICT_WF: u32 = 512;
}

/// Per-call byte limits for [`Document::parse_with_limits`]. Nesting is
/// controlled separately by [`ParseOptions::max_depth`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ParseLimits {
    /// Maximum length of the input slice, checked before parsing. Zero is unlimited.
    pub max_input_bytes: usize,
    /// Total DTD entity expansion budget, including the engine's per-reference
    /// charge. Zero keeps the engine default (the greater of 1 MB and 5 times
    /// the input length). Incompatible with [`parse_flags::ALLOW_HUGE_EXPANSION`].
    pub max_entity_expansion: usize,
}

/// Per-call parse options (the engine's `LeptrisParseOptions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseOptions {
    /// 0 = engine default (256); >0 = nesting cap.
    pub max_depth: u32,
    /// -1 = keep the thread default, 0 = lenient, 1 = strict W3C.
    pub strict_mode: i32,
    /// Recover structural errors. Fatal errors can yield an empty document
    /// unless an explicit parser policy requires failure (see
    /// [`Document::parse_with_limits`]).
    pub recover: bool,
    /// A [`parse_flags`] bitset.
    pub flags: u32,
}

impl Default for ParseOptions {
    fn default() -> Self {
        ParseOptions {
            max_depth: 0,
            strict_mode: -1,
            recover: false,
            flags: 0,
        }
    }
}

/// Details of the most recent failed document parse on this thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    /// 1-based line (0 when the engine recorded none).
    pub line: i32,
    /// 1-based byte column (0 when the engine recorded none).
    pub column: i32,
}

thread_local! {
    // Input size is checked before calling the engine, whose public error
    // channel is read-only. Keep the byte counts until the next failure.
    static INPUT_LIMIT_ERROR: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
}

/// The most recent failed document parse on this thread, or `None` when
/// none was recorded. Input-size rejections have no source position.
pub fn last_parse_error() -> Option<ParseError> {
    if let Some((size, limit)) = INPUT_LIMIT_ERROR.get() {
        return Some(ParseError {
            message: format!(
                "input size of {size} bytes exceeds max_input_bytes limit of {limit} bytes"
            ),
            line: 0,
            column: 0,
        });
    }
    unsafe {
        let p = ffi::leptris_last_error();
        if p.is_null() {
            return None;
        }
        let message = CStr::from_ptr(p).to_string_lossy().into_owned();
        let (mut line, mut column): (c_int, c_int) = (0, 0);
        ffi::leptris_last_error_position(&mut line, &mut column);
        Some(ParseError {
            message,
            line,
            column,
        })
    }
}

impl Document {
    /// Create an empty document (no root element) to build trees
    /// bottom-up with [`Document::create_element`] and
    /// [`Document::set_root`].
    pub fn new() -> Result<Document> {
        let raw = unsafe { ffi::leptris_document_create() };
        if raw.is_null() {
            return Err(Error::Memory);
        }
        Ok(Document { raw })
    }

    /// Parse XML with per-call options (nesting cap, strict/lenient
    /// mode, recover, and the [`parse_flags`] bitset).
    pub fn parse_with_options(xml: &[u8], options: &ParseOptions) -> Result<Document> {
        Self::parse_with_limits(xml, options, &ParseLimits::default())
    }

    /// Parse XML with explicit input and entity limits. A policy violation
    /// returns [`Error::Parse`]. When a depth or expansion cap or DOCTYPE
    /// rejection is requested, recovery can still repair structural errors
    /// but cannot turn a fatal error into a successful empty document.
    /// DOCTYPE rejection and custom expansion limits require libleptris
    /// 1.10.6 or later. Older engines return [`Error::NotImplemented`].
    pub fn parse_with_limits(
        xml: &[u8],
        options: &ParseOptions,
        limits: &ParseLimits,
    ) -> Result<Document> {
        if limits.max_input_bytes != 0 && xml.len() > limits.max_input_bytes {
            INPUT_LIMIT_ERROR.set(Some((xml.len(), limits.max_input_bytes)));
            return Err(Error::Parse);
        }
        if limits.max_entity_expansion != 0
            && options.flags & parse_flags::ALLOW_HUGE_EXPANSION != 0
        {
            return Err(Error::InvalidArg);
        }
        let flags = guards::checked_flags(options.flags).map_err(|_| Error::InvalidArg)?;
        let max_depth =
            guards::checked_max_depth(options.max_depth).map_err(|_| Error::InvalidArg)?;
        let dtd_policy =
            limits.max_entity_expansion != 0 || options.flags & parse_flags::REJECT_DOCTYPE != 0;
        if dtd_policy {
            // Older shared libraries can silently ignore both the new flag
            // and the trailing size_t. 1.10.6 is the first verified layout.
            let (mut major, mut minor, mut patch) = (0, 0, 0);
            unsafe { ffi::leptris_version_components(&mut major, &mut minor, &mut patch) };
            if (major, minor, patch) < (1, 10, 6) {
                return Err(Error::NotImplemented);
            }
        }
        let opts = ffi::LeptrisParseOptions {
            flags,
            strict_mode: options.strict_mode as c_int,
            max_depth,
            recover: options.recover as c_int,
            max_entity_expansion: limits.max_entity_expansion,
        };
        let mut status: i32 = ffi::LEPTRIS_OK;
        let raw = unsafe {
            ffi::leptris_parse_string_ex(
                xml.as_ptr() as *const c_char,
                xml.len(),
                &opts,
                &mut status,
            )
        };
        let doc = Self::from_parse_result(raw, status)?;
        if (dtd_policy || max_depth != 0) && status != ffi::LEPTRIS_OK {
            return Err(Error::from_status(status));
        }
        Ok(doc)
    }

    /// Whether the document carries a DOCTYPE declaration.
    pub fn has_doctype(&self) -> bool {
        !unsafe { ffi::leptris_document_internal_subset(self.raw) }.is_null()
    }

    /// The document's child chain: prolog nodes, the root element,
    /// then epilog nodes — every kind, document order.
    pub fn children(&self) -> NodeChildren<'_> {
        let first = unsafe { ffi::leptris_document_first_child(self.raw) };
        NodeChildren {
            next: if first.is_null() {
                None
            } else {
                Some(Node {
                    raw: first,
                    doc: self,
                })
            },
        }
    }

    /// Create a detached element owned by this document.
    pub fn create_element(&self, name: &str) -> Result<Node<'_>> {
        let cname = CString::new(name).map_err(|_| Error::InvalidArg)?;
        let raw = unsafe {
            ffi::leptris_element_new_with_attributes(
                self.raw,
                cname.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
        if raw.is_null() {
            return Err(Error::Memory);
        }
        Ok(Node {
            raw: raw as ffi::LeptrisNodeRef,
            doc: self,
        })
    }

    /// Create a detached text node owned by this document.
    pub fn create_text(&self, text: &str) -> Result<Node<'_>> {
        let ctext = CString::new(text).map_err(|_| Error::InvalidArg)?;
        let raw = unsafe { ffi::leptris_text_node_create(self.raw, ctext.as_ptr()) };
        if raw.is_null() {
            return Err(Error::Memory);
        }
        Ok(Node { raw, doc: self })
    }

    /// Create a detached comment node owned by this document.
    pub fn create_comment(&self, text: &str) -> Result<Node<'_>> {
        let ctext = CString::new(text).map_err(|_| Error::InvalidArg)?;
        let raw = unsafe { ffi::leptris_comment_node_create(self.raw, ctext.as_ptr()) };
        if raw.is_null() {
            return Err(Error::Memory);
        }
        Ok(Node { raw, doc: self })
    }

    /// Create a detached CDATA section owned by this document.
    pub fn create_cdata(&self, text: &str) -> Result<Node<'_>> {
        let ctext = CString::new(text).map_err(|_| Error::InvalidArg)?;
        let raw = unsafe { ffi::leptris_cdata_node_create(self.raw, ctext.as_ptr()) };
        if raw.is_null() {
            return Err(Error::Memory);
        }
        Ok(Node { raw, doc: self })
    }

    /// Create a detached processing-instruction node owned by this
    /// document. `data` may be empty.
    pub fn create_pi(&self, target: &str, data: &str) -> Result<Node<'_>> {
        let ctarget = CString::new(target).map_err(|_| Error::InvalidArg)?;
        let cdata = CString::new(data).map_err(|_| Error::InvalidArg)?;
        let raw =
            unsafe { ffi::leptris_pi_node_create(self.raw, ctarget.as_ptr(), cdata.as_ptr()) };
        if raw.is_null() {
            return Err(Error::Memory);
        }
        Ok(Node { raw, doc: self })
    }

    /// Add a document-level processing instruction at the end of
    /// the prolog (before the root element).
    pub fn add_pi(&self, target: &str, data: &str) -> Result<Node<'_>> {
        let ctarget = CString::new(target).map_err(|_| Error::InvalidArg)?;
        let cdata = CString::new(data).map_err(|_| Error::InvalidArg)?;
        let raw =
            unsafe { ffi::leptris_document_add_pi(self.raw, ctarget.as_ptr(), cdata.as_ptr()) };
        if raw.is_null() {
            return Err(Error::InvalidArg);
        }
        Ok(Node { raw, doc: self })
    }

    /// Append a document-level processing instruction at the end of
    /// the document-children chain (epilog, after the root element).
    pub fn append_pi(&self, target: &str, data: &str) -> Result<Node<'_>> {
        let ctarget = CString::new(target).map_err(|_| Error::InvalidArg)?;
        let cdata = CString::new(data).map_err(|_| Error::InvalidArg)?;
        let raw =
            unsafe { ffi::leptris_document_append_pi(self.raw, ctarget.as_ptr(), cdata.as_ptr()) };
        if raw.is_null() {
            return Err(Error::InvalidArg);
        }
        Ok(Node { raw, doc: self })
    }

    /// Append a document-level comment at the end of the
    /// document-children chain (epilog, after the root element).
    pub fn add_comment(&self, content: &str) -> Result<Node<'_>> {
        let ccontent = CString::new(content).map_err(|_| Error::InvalidArg)?;
        let raw = unsafe { ffi::leptris_document_add_comment(self.raw, ccontent.as_ptr()) };
        if raw.is_null() {
            return Err(Error::InvalidArg);
        }
        Ok(Node { raw, doc: self })
    }

    /// Insert a comment at the end of the prolog, just before the root.
    pub fn add_comment_before_root(&self, content: &str) -> Result<Node<'_>> {
        let content = CString::new(content).map_err(|_| Error::InvalidArg)?;
        let raw =
            unsafe { ffi::leptris_document_add_comment_before_root(self.raw, content.as_ptr()) };
        if raw.is_null() {
            return Err(Error::InvalidArg);
        }
        Ok(Node { raw, doc: self })
    }

    /// Remove a document-level comment or PI node from the
    /// document-children chain.
    pub fn remove_child(&self, node: Node<'_>) -> Result<()> {
        let st = unsafe { ffi::leptris_document_remove_child(self.raw, node.raw) };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// Set (attach) the document's root element.
    pub fn set_root(&self, root: Node<'_>) -> Result<()> {
        let root = root.element().ok_or(Error::InvalidArg)?;
        let st = unsafe { ffi::leptris_document_set_root(self.raw, root.raw) };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }
}

/// Node kinds for mixed child walks (the engine's node-type codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Element,
    Text,
    Comment,
    CData,
    Pi,
    DocType,
    Attribute,
    Other,
}

/// A node of any kind, borrowed from its document for its lifetime.
#[derive(Clone, Copy)]
pub struct Node<'doc> {
    raw: ffi::LeptrisNodeRef,
    doc: &'doc Document,
}

impl<'a, 'b> PartialEq<Node<'b>> for Node<'a> {
    /// Handle identity: two `Node`s are equal when they wrap the same
    /// engine node.
    fn eq(&self, other: &Node<'b>) -> bool {
        std::ptr::eq(self.raw, other.raw)
    }
}

impl Eq for Node<'_> {}

impl<'doc> Node<'doc> {
    /// The node's kind.
    pub fn kind(&self) -> NodeKind {
        match unsafe { ffi::leptris_node_get_type(self.raw) } {
            ffi::LEPTRIS_NODE_TYPE_ELEMENT => NodeKind::Element,
            ffi::LEPTRIS_NODE_TYPE_TEXT => NodeKind::Text,
            ffi::LEPTRIS_NODE_TYPE_COMMENT => NodeKind::Comment,
            ffi::LEPTRIS_NODE_TYPE_CDATA => NodeKind::CData,
            ffi::LEPTRIS_NODE_TYPE_PI => NodeKind::Pi,
            ffi::LEPTRIS_NODE_TYPE_DOCTYPE => NodeKind::DocType,
            ffi::LEPTRIS_NODE_TYPE_ATTRIBUTE => NodeKind::Attribute,
            _ => NodeKind::Other,
        }
    }

    /// The element handle for an element-kind node.
    pub fn element(&self) -> Option<Element<'doc>> {
        if self.kind() != NodeKind::Element {
            return None;
        }
        Some(Element {
            raw: self.raw as *mut ffi::LeptrisElement,
            doc: self.doc,
        })
    }

    /// The node's text content (borrowed): a text/CDATA node's data,
    /// a comment's content, a PI's data, or an element's concatenated
    /// text. `None` for kinds that carry no text.
    pub fn text(&self) -> Option<&'doc str> {
        unsafe {
            let p: *const c_char = match self.kind() {
                NodeKind::Text => ffi::leptris_text_node_get_content(self.raw) as *const c_char,
                NodeKind::Comment => ffi::leptris_comment_node_get_content(self.raw),
                NodeKind::CData => ffi::leptris_cdata_node_get_content(self.raw),
                NodeKind::Pi => ffi::leptris_pi_node_get_data(self.raw),
                NodeKind::Element => {
                    ffi::leptris_element_text(self.raw as *mut ffi::LeptrisElement)
                }
                _ => return None,
            };
            cstr_opt(p)
        }
    }

    /// Name of a reference preserved by [`parse_flags::KEEP_ENTITY_REFS`],
    /// without `&` or `;`. Returns `None` for other nodes.
    pub fn entity_ref_name(&self) -> Option<&'doc str> {
        unsafe { cstr_opt(ffi::leptris_entity_ref_node_name(self.raw)) }
    }

    /// Replace a text, comment, or CDATA node's content.
    ///
    /// Returns [`Error::InvalidArg`] for any other node kind or for
    /// content containing a NUL byte.
    pub fn set_text_content(&self, content: &str) -> Result<()> {
        let c = CString::new(content).map_err(|_| Error::InvalidArg)?;
        let st = unsafe {
            match self.kind() {
                NodeKind::Text => ffi::leptris_text_node_set_content(self.raw, c.as_ptr()),
                NodeKind::Comment => ffi::leptris_comment_node_set_content(self.raw, c.as_ptr()),
                NodeKind::CData => ffi::leptris_cdata_node_set_content(self.raw, c.as_ptr()),
                _ => return Err(Error::InvalidArg),
            }
        };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// The processing instruction's target (PI-kind nodes only).
    pub fn pi_target(&self) -> Option<&'doc str> {
        if self.kind() != NodeKind::Pi {
            return None;
        }
        unsafe { cstr_opt(ffi::leptris_pi_node_get_target(self.raw)) }
    }

    /// The parent element as a node handle (`None` at the root).
    pub fn parent(&self) -> Option<Node<'doc>> {
        let raw = unsafe { ffi::leptris_node_parent(self.raw) };
        if raw.is_null() {
            None
        } else {
            Some(Node {
                raw: raw as ffi::LeptrisNodeRef,
                doc: self.doc,
            })
        }
    }

    /// The next sibling node, any kind.
    pub fn next_sibling(&self) -> Option<Node<'doc>> {
        let raw = unsafe { ffi::leptris_node_next_sibling(self.raw) };
        if raw.is_null() {
            None
        } else {
            Some(Node { raw, doc: self.doc })
        }
    }

    /// Child nodes across every kind, document order.
    pub fn children(&self) -> NodeChildren<'doc> {
        let first = unsafe { ffi::leptris_node_first_child(self.raw) };
        NodeChildren {
            next: if first.is_null() {
                None
            } else {
                Some(Node {
                    raw: first,
                    doc: self.doc,
                })
            },
        }
    }

    /// Detach this node from its parent. The node survives, owned by
    /// its document.
    pub fn remove(&self) -> Result<()> {
        let st = unsafe { ffi::leptris_node_unlink(self.raw) };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }
}

/// Iterator over mixed child nodes.
pub struct NodeChildren<'doc> {
    next: Option<Node<'doc>>,
}

impl<'doc> Iterator for NodeChildren<'doc> {
    type Item = Node<'doc>;

    fn next(&mut self) -> Option<Node<'doc>> {
        let cur = self.next?;
        self.next = cur.next_sibling();
        Some(cur)
    }
}

/// One namespace declaration on an element (`xmlns` / `xmlns:p`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamespaceDecl<'doc> {
    /// `None` for the default namespace (`xmlns="..."`).
    pub prefix: Option<&'doc str>,
    pub uri: &'doc str,
}

/// One attribute row with its namespace data (batched snapshot).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeRow {
    /// The attribute's name as written (`p:x` or `x`).
    pub name: String,
    pub value: String,
    /// The prefix as spelled (`None` when no-namespace).
    pub prefix: Option<String>,
    /// The resolved namespace URI (`None` when no-namespace).
    pub namespace: Option<String>,
}

impl<'doc> Element<'doc> {
    /// This element as a node handle (mixed child lists, unlink).
    pub fn as_node(&self) -> Node<'doc> {
        Node {
            raw: self.raw as ffi::LeptrisNodeRef,
            doc: self.doc,
        }
    }

    /// The element's namespace prefix, if any.
    pub fn prefix(&self) -> Option<&'doc str> {
        unsafe { cstr_opt(ffi::leptris_element_prefix(self.raw)) }
    }

    /// The element's resolved namespace URI, if any.
    pub fn namespace_uri(&self) -> Option<&'doc str> {
        unsafe {
            let ns = ffi::leptris_element_namespace(self.raw);
            if ns.is_null() {
                return None;
            }
            cstr_opt(ffi::leptris_namespace_uri(ns))
        }
    }

    /// The namespace declarations written on this element, in
    /// document order.
    pub fn namespace_declarations(&self) -> Vec<NamespaceDecl<'doc>> {
        let count = unsafe { ffi::leptris_element_namespace_count(self.raw) };
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            unsafe {
                let prefix = cstr_opt(ffi::leptris_element_namespace_decl_prefix(self.raw, i));
                let uri =
                    cstr_opt(ffi::leptris_element_namespace_decl_uri(self.raw, i)).unwrap_or("");
                out.push(NamespaceDecl { prefix, uri });
            }
        }
        out
    }

    /// Child nodes across every kind, document order.
    pub fn child_nodes(&self) -> NodeChildren<'doc> {
        self.as_node().children()
    }

    /// Every attribute's name, value, prefix and resolved namespace
    /// URI in one batched snapshot (the engine's
    /// `leptris_element_attributes_snapshot`).
    pub fn attribute_rows(&self) -> Result<Vec<AttributeRow>> {
        let elem = self.raw;
        // The engine's per-element attr_count is a single byte: past 255
        // attributes it wraps (leptris#1456/#2xxx class), and the
        // snapshot's offset arrays must still cover every linked
        // attribute or the write overruns them. Count the linked list
        // and take the larger of the two.
        let linked = self.attributes().count();
        let declared = unsafe { ffi::leptris_element_attribute_count(elem) };
        if linked == 0 {
            return Ok(Vec::new());
        }
        if linked != declared {
            // attr_count wrapped (a byte): the snapshot's trailing
            // offset write lands on an interior slot. Walk the
            // attribute handles instead.
            let mut out = Vec::with_capacity(linked);
            let mut attr = unsafe { ffi::leptris_element_first_attribute(elem) };
            while !attr.is_null() {
                unsafe {
                    let name = cstr_opt(ffi::leptris_attribute_get_name(attr))
                        .unwrap_or("")
                        .to_string();
                    let value = cstr_opt(ffi::leptris_attribute_get_value(elem, attr))
                        .unwrap_or("")
                        .to_string();
                    let prefix = cstr_opt(ffi::leptris_attribute_prefix(attr)).map(str::to_string);
                    let namespace =
                        cstr_opt(ffi::leptris_attribute_namespace_uri(attr)).map(str::to_string);
                    out.push(AttributeRow {
                        name,
                        value,
                        prefix,
                        namespace,
                    });
                    attr = ffi::leptris_attribute_next(attr);
                }
            }
            return Ok(out);
        }
        let count = linked;
        let cap = unsafe {
            ffi::leptris_element_attributes_snapshot(
                elem,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
            )
        };
        if cap == usize::MAX {
            return Err(Error::InvalidArg);
        }
        for _ in 0..2 {
            let mut names = vec![0u8; cap];
            let mut values = vec![0u8; cap];
            let mut prefixes = vec![0u8; cap];
            let mut uris = vec![0u8; cap];
            let mut name_offsets = vec![0usize; count + 1];
            let mut value_offsets = vec![0usize; count + 1];
            let mut prefix_offsets = vec![0usize; count + 1];
            let mut uri_offsets = vec![0usize; count + 1];
            let st = unsafe {
                ffi::leptris_element_attributes_snapshot(
                    elem,
                    names.as_mut_ptr() as *mut c_char,
                    cap,
                    name_offsets.as_mut_ptr(),
                    values.as_mut_ptr() as *mut c_char,
                    cap,
                    value_offsets.as_mut_ptr(),
                    prefixes.as_mut_ptr() as *mut c_char,
                    cap,
                    prefix_offsets.as_mut_ptr(),
                    uris.as_mut_ptr() as *mut c_char,
                    cap,
                    uri_offsets.as_mut_ptr(),
                )
            };
            if st != 0 {
                continue;
            }
            let lane = |blob: &[u8], offsets: &[usize], i: usize| -> Result<String> {
                guards::lane_str(blob, offsets[i]).map_err(|_| Error::InvalidArg)
            };
            let mut out = Vec::with_capacity(count);
            for i in 0..count {
                let no_ns = uri_offsets[i] == usize::MAX;
                out.push(AttributeRow {
                    name: lane(&names, &name_offsets, i)?,
                    value: lane(&values, &value_offsets, i)?,
                    prefix: if no_ns {
                        None
                    } else {
                        Some(lane(&prefixes, &prefix_offsets, i)?)
                    },
                    namespace: if no_ns {
                        None
                    } else {
                        Some(lane(&uris, &uri_offsets, i)?)
                    },
                });
            }
            return Ok(out);
        }
        Err(Error::InvalidArg)
    }

    /// Set (or replace) an attribute on this element.
    pub fn set_attribute(&self, name: &str, value: &str) -> Result<()> {
        let cname = CString::new(name).map_err(|_| Error::InvalidArg)?;
        let cvalue = CString::new(value).map_err(|_| Error::InvalidArg)?;
        let st = unsafe {
            ffi::leptris_element_set_attribute(self.raw, cname.as_ptr(), cvalue.as_ptr())
        };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// Remove an attribute by its name as spelled. `Ok(true)` when
    /// removed, `Ok(false)` when there is no such attribute.
    pub fn remove_attribute(&self, name: &str) -> Result<bool> {
        let cname = CString::new(name).map_err(|_| Error::InvalidArg)?;
        let st = unsafe { ffi::leptris_element_remove_attribute(self.raw, cname.as_ptr()) };
        match st {
            ffi::LEPTRIS_OK => Ok(true),
            ffi::LEPTRIS_ERROR_NOT_FOUND => Ok(false),
            other => Err(Error::from_status(other)),
        }
    }

    /// Declare `xmlns[:prefix]="uri"` on this element.
    pub fn add_namespace_definition(&self, prefix: Option<&str>, uri: &str) -> Result<()> {
        let cprefix = match prefix {
            Some(p) => Some(CString::new(p).map_err(|_| Error::InvalidArg)?),
            None => None,
        };
        let curi = CString::new(uri).map_err(|_| Error::InvalidArg)?;
        let st = unsafe {
            ffi::leptris_element_add_namespace_definition(
                self.raw,
                cprefix.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
                curi.as_ptr(),
            )
        };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// Adopt the prefix of an in-scope declaration for this URI, or detach
    /// the namespace with `None`. For a default namespace, use
    /// [`Element::add_namespace_definition`] with a `None` prefix.
    pub fn set_namespace(&self, uri: Option<&str>) -> Result<()> {
        let curi = match uri {
            Some(u) => Some(CString::new(u).map_err(|_| Error::InvalidArg)?),
            None => None,
        };
        let st = unsafe {
            ffi::leptris_element_set_namespace(
                self.raw,
                curi.as_ref().map_or(std::ptr::null(), |u| u.as_ptr()),
            )
        };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// Append a child node owned by the same document. Returns the
    /// installed node handle.
    pub fn add_child(&self, child: Node<'doc>) -> Result<Node<'doc>> {
        let mut installed: usize = 0;
        let st = unsafe {
            ffi::leptris_element_add_child_addr_installed(
                self.raw as usize,
                child.raw as usize,
                &mut installed,
            )
        };
        if st != ffi::LEPTRIS_OK || installed == 0 {
            let code = if st != ffi::LEPTRIS_OK {
                st
            } else {
                ffi::LEPTRIS_ERROR_MEMORY
            };
            return Err(Error::from_status(code));
        }
        Ok(Node {
            raw: installed as ffi::LeptrisNodeRef,
            doc: self.doc,
        })
    }

    /// Insert `node` immediately before this element.
    pub fn insert_before(&self, node: Node<'doc>) -> Result<()> {
        let st = unsafe {
            ffi::leptris_element_insert_before(self.raw, node.raw as *mut ffi::LeptrisElement)
        };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// Insert `node` immediately after this element.
    pub fn insert_after(&self, node: Node<'doc>) -> Result<()> {
        let st = unsafe {
            ffi::leptris_element_insert_after(self.raw, node.raw as *mut ffi::LeptrisElement)
        };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// Detach every child of this element.
    pub fn clear_children(&self) -> Result<()> {
        let st = unsafe { ffi::leptris_element_remove_children(self.raw) };
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }
}
