//! wasm-bindgen face over the compiled-in engine (leptris#1900 slice 2).
//!
//! Only compiled for wasm32 + the `wasm` feature: the engine is linked
//! statically by build.rs (wasm/shim/ supplies the freestanding libc),
//! so the raw C ABI is callable directly — no dlopen layer.

#![allow(non_snake_case)]

use crate::ffi;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use wasm_bindgen::prelude::*;

extern "C" {
    fn shim_fs_register(path: *const c_char, data: *const u8, len: usize) -> c_int;
    fn shim_fs_has(path: *const c_char) -> c_int;
    fn shim_fs_clear();
}

/// Register file contents under a virtual path so the engine's
/// path-based APIs (xsd compile set, schemaLocation imports) can read
/// them inside the freestanding wasm environment. Re-registering the
/// same path replaces its contents.
#[wasm_bindgen]
pub fn register_file(path: String, bytes: Vec<u8>) -> Result<(), JsError> {
    let cpath =
        CString::new(path.as_str()).map_err(|_| JsError::new("path contains a NUL byte"))?;
    let rc = unsafe { shim_fs_register(cpath.as_ptr(), bytes.as_ptr(), bytes.len()) };
    if rc != 0 {
        return Err(JsError::new("register_file failed (out of memory)"));
    }
    Ok(())
}

/// Drop every registered virtual file and reset any open handles.
#[wasm_bindgen]
pub fn clear_registered_files() {
    unsafe { shim_fs_clear() };
}

/// One attribute row of the batched snapshot: name and value always
/// carry; prefix/uri are undefined for no-namespace attributes.
#[wasm_bindgen]
#[derive(Clone)]
pub struct WasmAttribute {
    name: String,
    value: String,
    prefix: Option<String>,
    uri: Option<String>,
}

#[wasm_bindgen]
impl WasmAttribute {
    #[wasm_bindgen(getter)]
    pub fn name(&self) -> String {
        self.name.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn value(&self) -> String {
        self.value.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn prefix(&self) -> Option<String> {
        self.prefix.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn uri(&self) -> Option<String> {
        self.uri.clone()
    }
}

/// The engine's capability descriptor (leptris#1905): the raw bitset
/// plus the descriptor version (bits append per the engine's
/// contract; the descriptor version gates shape changes).
#[wasm_bindgen]
pub struct WasmCapabilities {
    caps: u64,
    descriptor_version: u32,
}

#[wasm_bindgen]
impl WasmCapabilities {
    #[wasm_bindgen(getter)]
    pub fn caps(&self) -> f64 {
        self.caps as f64
    }

    #[wasm_bindgen(getter)]
    pub fn descriptor_version(&self) -> u32 {
        self.descriptor_version
    }

    /// Whether the engine serves the given LEPTRIS_CAP_* bit value.
    pub fn serves(&self, bit: f64) -> bool {
        self.caps & (bit as u64) != 0
    }
}

/// A parsed document living in engine (wasm linear) memory.
#[wasm_bindgen]
pub struct WasmDocument {
    raw: *mut ffi::LeptrisDocument,
}

/// A compiled XSD schema. Owns its engine-side memory.
/// [`WasmSchema::validate_doc`] answers validity;
/// [`WasmSchema::last_errors`] returns the rows of the most recent
/// run.
#[wasm_bindgen]
pub struct WasmSchema {
    raw: *mut ffi::LeptrisXsdSchema,
}

impl Drop for WasmSchema {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ffi::leptris_xsd_free(self.raw) };
        }
    }
}

/// The engine's capability descriptor (leptris#1905): what THIS
/// installed engine serves, as a versioned bitset. Bits append per
/// the engine's contract; decode against the LEPTRIS_CAP_* layout of
/// the reported descriptor version.
#[wasm_bindgen]
pub fn engine_capabilities() -> WasmCapabilities {
    let raw = unsafe { ffi::leptris_capabilities() };
    WasmCapabilities {
        caps: raw.caps,
        descriptor_version: raw.descriptor_version,
    }
}

/// Compile a schema SET: every listed document's declarations merge
/// into ONE schema (imports resolve across the set; the first
/// document's targetNamespace is the schema's). Paths resolve
/// relative to each document's own directory — register every file
/// the set will touch (heads and imported members) under the exact
/// virtual path first via register_file(); unregistered paths fail.
#[wasm_bindgen]
pub fn compile_xsd_set(paths: Vec<String>) -> Result<WasmSchema, JsError> {
    if paths.is_empty() {
        return Err(JsError::new("schema set needs at least one path"));
    }
    let cpaths: Vec<CString> = paths
        .iter()
        .map(|p| CString::new(p.as_str()))
        .collect::<Result<_, _>>()
        .map_err(|_| JsError::new("schema path contains a NUL byte"))?;
    for (p, cp) in paths.iter().zip(&cpaths) {
        if unsafe { shim_fs_has(cp.as_ptr()) } == 0 {
            return Err(JsError::new(&format!(
                "schema path not registered: {p} — call register_file() for every \
                 document the set will read (heads and imported members) first"
            )));
        }
    }
    let ptrs: Vec<*const std::os::raw::c_char> = cpaths.iter().map(|p| p.as_ptr()).collect();
    let mut st = ffi::LEPTRIS_OK;
    let raw = unsafe { ffi::leptris_xsd_compile_set(ptrs.as_ptr(), ptrs.len(), &mut st) };
    finish_schema(raw, st, "leptris xsd compile_set")
}

/// The engine's XSD compile faces return an ERROR-CARRYING HANDLE on
/// failure (non-NULL with status set) — the status is authoritative.
/// Surface the engine's error text and drop the handle.
fn finish_schema(
    raw: *mut ffi::LeptrisXsdSchema,
    st: ffi::LeptrisStatus,
    what: &str,
) -> Result<WasmSchema, JsError> {
    if st != ffi::LEPTRIS_OK {
        let mut msg = String::new();
        if !raw.is_null() {
            let p = unsafe { ffi::leptris_xsd_error(raw) };
            if !p.is_null() {
                msg = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
            }
            unsafe { ffi::leptris_xsd_free(raw) };
        }
        return Err(JsError::new(&format!("{what} failed (status {st}): {msg}")));
    }
    if raw.is_null() {
        return Err(JsError::new(&format!("{what} failed (status {st})")));
    }
    Ok(WasmSchema { raw })
}

/// Parse an HTML string through the engine's WHATWG-conformant HTML
/// mode (implied head/body, void elements, case-normalized names).
#[wasm_bindgen]
pub fn parse_html(html: &str) -> Result<WasmDocument, JsError> {
    let chtml = CString::new(html).map_err(|_| JsError::new("html contains a NUL byte"))?;
    let mut st = ffi::LEPTRIS_OK;
    let raw = unsafe { ffi::leptris_parse_html_string(chtml.as_ptr(), html.len(), &mut st) };
    if raw.is_null() {
        return Err(JsError::new(&format!(
            "leptris html parse failed (status {st})"
        )));
    }
    Ok(WasmDocument { raw })
}

/// Compile an XSD schema (tier-1 subset). For multi-document schemas
/// (xsd:import / xsd:include across files) use register_file() +
/// compile_xsd_set().
#[wasm_bindgen]
pub fn compile_xsd(xsd: &str) -> Result<WasmSchema, JsError> {
    let cxsd = CString::new(xsd).map_err(|_| JsError::new("xsd contains a NUL byte"))?;
    let mut st: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
    let raw = unsafe { ffi::leptris_xsd_compile(cxsd.as_ptr(), xsd.len(), &mut st) };
    finish_schema(raw, st, "leptris xsd compile")
}

#[wasm_bindgen]
impl WasmSchema {
    /// Validate a document: Ok(true) valid, Ok(false) invalid (fetch
    /// the rows via `last_errors`), Err on bad args.
    pub fn validate_doc(&self, doc: &WasmDocument) -> Result<bool, JsError> {
        let r = unsafe { ffi::leptris_xsd_validate(self.raw, doc.raw) };
        if r < 0 {
            return Err(JsError::new("leptris xsd validation failed"));
        }
        Ok(r == 1)
    }

    /// The error rows of the most recent validate run (schema-owned;
    /// replaced by the next run).
    pub fn last_errors(&self) -> Vec<String> {
        unsafe {
            let n = ffi::leptris_xsd_error_count(self.raw);
            (0..n)
                .filter_map(|i| {
                    let p = ffi::leptris_xsd_error_at(self.raw, i);
                    if p.is_null() {
                        None
                    } else {
                        Some(CStr::from_ptr(p).to_string_lossy().into_owned())
                    }
                })
                .collect()
        }
    }
}

impl Drop for WasmDocument {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ffi::leptris_document_free(self.raw) };
        }
    }
}

#[wasm_bindgen]
impl WasmDocument {
    /// Parse an XML string. Errors carry the engine's LeptrisStatus.
    #[wasm_bindgen(constructor)]
    pub fn parse(xml: &str) -> Result<WasmDocument, JsError> {
        let cxml = CString::new(xml).map_err(|_| JsError::new("xml contains a NUL byte"))?;
        let mut st: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
        let raw = unsafe { ffi::leptris_parse_string(cxml.as_ptr(), xml.len(), &mut st) };
        if raw.is_null() {
            return Err(parse_failure(st));
        }
        Ok(WasmDocument { raw })
    }

    /// Parse with per-call options. The engine offers: a nesting cap
    /// (`max_depth`), strict/lenient mode, recover mode, and the
    /// `LeptrisParseFlags` bitset.
    pub fn parse_with_options(
        xml: &str,
        options: &WasmParseOptions,
    ) -> Result<WasmDocument, JsError> {
        let cxml = CString::new(xml).map_err(|_| JsError::new("xml contains a NUL byte"))?;
        let opts = ffi::LeptrisParseOptions {
            flags: crate::guards::checked_flags(options.flags).map_err(|m| JsError::new(&m))?,
            strict_mode: options.strict_mode,
            max_depth: crate::guards::checked_max_depth(options.max_depth)
                .map_err(|m| JsError::new(&m))?,
            recover: options.recover as c_int,
            max_entity_expansion: 0,
        };
        let mut st: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
        let raw = unsafe { ffi::leptris_parse_string_ex(cxml.as_ptr(), xml.len(), &opts, &mut st) };
        if raw.is_null() {
            return Err(parse_failure(st));
        }
        Ok(WasmDocument { raw })
    }

    /// Evaluate an XPath expression; the string-value of the result.
    pub fn xpath(&self, expression: &str) -> Result<String, JsError> {
        let cexpr =
            CString::new(expression).map_err(|_| JsError::new("xpath contains a NUL byte"))?;
        let result =
            unsafe { ffi::leptris_xpath_eval(self.raw, std::ptr::null_mut(), cexpr.as_ptr()) };
        if result.is_null() {
            return Err(JsError::new("leptris xpath evaluation failed"));
        }
        let s = unsafe { take_string(ffi::leptris_xpath_result_string(result)) };
        unsafe { ffi::leptris_xpath_result_free(result) };
        s.map_err(|_| JsError::new("result string materialization failed"))
    }

    /// Count nodes matching the expression.
    pub fn xpath_count(&self, expression: &str) -> Result<usize, JsError> {
        let cexpr =
            CString::new(expression).map_err(|_| JsError::new("xpath contains a NUL byte"))?;
        let result =
            unsafe { ffi::leptris_xpath_eval(self.raw, std::ptr::null_mut(), cexpr.as_ptr()) };
        if result.is_null() {
            return Err(JsError::new("leptris xpath evaluation failed"));
        }
        let n = unsafe { ffi::leptris_xpath_result_count(result) };
        unsafe { ffi::leptris_xpath_result_free(result) };
        Ok(n)
    }

    /// Serialize the document back to XML.
    pub fn to_xml(&self) -> Result<String, JsError> {
        unsafe {
            take_string(ffi::leptris_document_serialize(
                self.raw,
                std::ptr::null_mut(),
            ))
        }
        .map_err(|_| JsError::new("serialization failed"))
    }

    /// Root element name.
    pub fn root_name(&self) -> Option<String> {
        let root = unsafe { ffi::leptris_document_root(self.raw) };
        if root.is_null() {
            return None;
        }
        unsafe {
            Some(
                CStr::from_ptr(ffi::leptris_element_name(root))
                    .to_string_lossy()
                    .into_owned(),
            )
        }
    }
}

/// Per-call parse options (the engine's `LeptrisParseOptions`).
///
/// The wasm binding uses the engine's default entity-expansion budget.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct WasmParseOptions {
    /// 0 = engine default (256), >0 = nesting cap. Values above
    /// `i32::MAX` are refused by `parse_with_options` (no wraparound).
    pub max_depth: u32,
    /// -1 = keep thread default (recommended), 0 = lenient, 1 = strict.
    pub strict_mode: i32,
    /// A failed parse yields an empty document instead of an error.
    pub recover: bool,
    /// `LeptrisParseFlags` bitset (values above `i32::MAX` are refused,
    /// no wraparound): 1 drop whitespace-only text,
    /// 2 DTD attribute defaults, 4 keep entity refs, 8 skip duplicate
    /// detection, 16 skip source positions, 32 recover.
    pub flags: u32,
}

#[wasm_bindgen]
impl WasmParseOptions {
    /// Engine defaults.
    #[wasm_bindgen(constructor)]
    pub fn new() -> WasmParseOptions {
        WasmParseOptions {
            max_depth: 0,
            strict_mode: -1,
            recover: false,
            flags: 0,
        }
    }
}

impl Default for WasmParseOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// The position and message of the most recent failed parse.
#[wasm_bindgen]
pub struct WasmParseError {
    message: String,
    line: u32,
    column: u32,
}

#[wasm_bindgen]
impl WasmParseError {
    #[wasm_bindgen(getter)]
    pub fn message(&self) -> String {
        self.message.clone()
    }

    /// 1-based line (0 when the engine recorded none).
    #[wasm_bindgen(getter)]
    pub fn line(&self) -> u32 {
        self.line
    }

    /// 1-based byte column (0 when the engine recorded none).
    #[wasm_bindgen(getter)]
    pub fn column(&self) -> u32 {
        self.column
    }
}

/// The engine's record of the most recent failed parse on this
/// thread, or undefined when none was recorded. Read it right after a
/// parse throws; a later parse overwrites it.
#[wasm_bindgen]
pub fn last_parse_error() -> Option<WasmParseError> {
    unsafe {
        let p = ffi::leptris_last_error();
        if p.is_null() {
            return None;
        }
        let (mut line, mut column): (c_int, c_int) = (0, 0);
        ffi::leptris_last_error_position(&mut line, &mut column);
        Some(WasmParseError {
            message: CStr::from_ptr(p).to_string_lossy().into_owned(),
            line: line.max(0) as u32,
            column: column.max(0) as u32,
        })
    }
}

/// The message of the error thrown for a failed parse: status,
/// engine message, and the 1-based position in a stable
/// `(line L, column C)` suffix.
pub(crate) fn parse_failure_message(st: ffi::LeptrisStatus) -> String {
    match last_parse_error() {
        Some(e) if e.line > 0 => format!(
            "leptris parse failed (status {st}): {} (line {}, column {})",
            e.message, e.line, e.column
        ),
        Some(e) => format!("leptris parse failed (status {st}): {}", e.message),
        None => format!("leptris parse failed (status {st})"),
    }
}

fn parse_failure(st: ffi::LeptrisStatus) -> JsError {
    JsError::new(&parse_failure_message(st))
}

/// Take ownership of an engine-allocated C string (leptris_free_string
/// contract) and convert to a Rust String.
unsafe fn take_string(p: *mut c_char) -> Result<String, ()> {
    if p.is_null() {
        return Err(());
    }
    let s = CStr::from_ptr(p as *const c_char)
        .to_string_lossy()
        .into_owned();
    // The mirror's free face (same name as the header's).
    extern "C" {
        fn leptris_free_string(str: *mut c_char);
    }
    leptris_free_string(p);
    let _ = c_int::MAX; // keep the c_int import honest when unused
    Ok(s)
}

/* ---- #15 faces: node handles, result shapes, write face ---------- */

/// Node kinds for mixed children/nodeset rows (engine LeptrisNodeKind).
#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WasmNodeKind {
    Element = 1,
    Text = 2,
    Comment = 3,
    Cdata = 4,
    Pi = 5,
    DocType = 6,
    Attribute = 7,
    Other = 0,
}

/// A node handle into a document living in engine memory. Reads are
/// bounds-checked by the engine; a handle stays valid for its
/// document's lifetime.
#[wasm_bindgen]
#[derive(Clone)]
pub struct WasmNode {
    doc: *mut ffi::LeptrisDocument,
    node: ffi::LeptrisNodeRef,
}

#[wasm_bindgen]
impl WasmNode {
    /// Element name (element-kind nodes only).
    pub fn name(&self) -> Option<String> {
        unsafe {
            let p = ffi::leptris_element_name(self.node as *mut ffi::LeptrisElement);
            if p.is_null() {
                return None;
            }
            /* document-owned: BORROW, never free */
            Some(CStr::from_ptr(p).to_string_lossy().into_owned())
        }
    }

    /// Text content (text-kind nodes read their data; element-kind
    /// read their concatenated text). Document-owned: borrowed.
    pub fn text(&self) -> Option<String> {
        unsafe {
            let p = match self.kind() {
                WasmNodeKind::Text => ffi::leptris_text_node_get_content(self.node),
                WasmNodeKind::Comment => ffi::leptris_comment_node_get_content(self.node),
                WasmNodeKind::Cdata => ffi::leptris_cdata_node_get_content(self.node),
                WasmNodeKind::Pi => ffi::leptris_pi_node_get_data(self.node),
                _ => ffi::leptris_element_text(self.node as *mut ffi::LeptrisElement),
            };
            if p.is_null() {
                return None;
            }
            Some(CStr::from_ptr(p).to_string_lossy().into_owned())
        }
    }

    /// The PI target (PI-kind nodes; None otherwise). The data rides
    /// text() — the DOM bridge builds createProcessingInstruction
    /// (target, data) from the pair.
    pub fn pi_target(&self) -> Option<String> {
        if self.kind() != WasmNodeKind::Pi {
            return None;
        }
        unsafe {
            let p = ffi::leptris_pi_node_get_target(self.node);
            if p.is_null() {
                return None;
            }
            Some(CStr::from_ptr(p).to_string_lossy().into_owned())
        }
    }

    /// Engine node kind.
    /// The node's identity token: stable for the document's
    /// lifetime (mutation re-links, never re-allocates), unique per
    /// node within one document. The live-face wrappers key their
    /// identity maps on this — one JS wrapper per node, no matter
    /// which face minted the handle.
    pub fn identity(&self) -> u32 {
        self.node as u32
    }

    pub fn kind(&self) -> WasmNodeKind {
        match unsafe { ffi::leptris_node_get_type(self.node) } {
            0 => WasmNodeKind::Element,
            1 => WasmNodeKind::Text,
            2 => WasmNodeKind::Comment,
            3 => WasmNodeKind::Cdata,
            4 => WasmNodeKind::Pi,
            5 => WasmNodeKind::DocType,
            6 => WasmNodeKind::Attribute,
            _ => WasmNodeKind::Other,
        }
    }

    /// Children across every kind the engine serves, document order.
    pub fn children(&self) -> Vec<WasmNode> {
        unsafe {
            let n = ffi::leptris_node_children(self.node, std::ptr::null_mut(), 0);
            if n == 0 {
                return Vec::new();
            }
            let mut nodes: Vec<ffi::LeptrisNodeRef> = vec![std::ptr::null_mut(); n];
            let got = ffi::leptris_node_children(self.node, nodes.as_mut_ptr(), n);
            nodes.truncate(got);
            nodes
                .into_iter()
                .map(|node| WasmNode {
                    doc: self.doc,
                    node,
                })
                .collect()
        }
    }

    /// Set an attribute (element-kind nodes).
    pub fn set_attribute(&self, name: &str, value: &str) -> Result<(), JsError> {
        let cname =
            CString::new(name).map_err(|_| JsError::new("attribute name contains a NUL byte"))?;
        let cvalue =
            CString::new(value).map_err(|_| JsError::new("attribute value contains a NUL byte"))?;
        let st = unsafe {
            ffi::leptris_element_set_attribute(
                self.node as *mut ffi::LeptrisElement,
                cname.as_ptr(),
                cvalue.as_ptr(),
            )
        };
        if st != ffi::LEPTRIS_OK {
            return Err(JsError::new("leptris set_attribute failed"));
        }
        Ok(())
    }

    /// Evaluate an XPath with THIS element as the context node (the
    /// engine's `leptris_xpath_eval` context argument): `.`/`@*`/
    /// `namespace-uri(.)` answer about the element itself in O(1)
    /// lookups, with no document-root positional path to walk.
    /// Returns the string-value of the result.
    pub fn xpath(&self, expression: &str) -> Result<String, JsError> {
        let cexpr =
            CString::new(expression).map_err(|_| JsError::new("xpath contains a NUL byte"))?;
        let result = unsafe {
            ffi::leptris_xpath_eval(
                self.doc,
                self.node as *mut ffi::LeptrisElement,
                cexpr.as_ptr(),
            )
        };
        if result.is_null() {
            return Err(JsError::new("leptris xpath evaluation failed"));
        }
        let s = unsafe { take_string(ffi::leptris_xpath_result_string(result)) };
        unsafe { ffi::leptris_xpath_result_free(result) };
        s.map_err(|_| JsError::new("result string materialization failed"))
    }

    /// Remove an attribute by its name as spelled (element-kind
    /// nodes). Ok(true) removed, Ok(false) no such attribute. The
    /// engine has no namespace-aware removal (no
    /// `leptris_element_remove_attribute_ns`); resolve the spelled
    /// name from `attribute_pairs()` (prefix + uri) and pass that.
    pub fn remove_attribute(&self, name: &str) -> Result<bool, JsError> {
        let cname =
            CString::new(name).map_err(|_| JsError::new("attribute name contains a NUL byte"))?;
        let st = unsafe {
            ffi::leptris_element_remove_attribute(
                self.node as *mut ffi::LeptrisElement,
                cname.as_ptr(),
            )
        };
        match st {
            ffi::LEPTRIS_OK => Ok(true),
            ffi::LEPTRIS_ERROR_NOT_FOUND => Ok(false),
            _ => Err(JsError::new(&format!(
                "leptris remove_attribute failed (status {st})"
            ))),
        }
    }

    /// The element's namespace URI (element-kind nodes), or undefined
    /// for a no-namespace element.
    pub fn namespace_uri(&self) -> Option<String> {
        unsafe {
            let ns = ffi::leptris_element_namespace(self.node as *mut ffi::LeptrisElement);
            if ns.is_null() {
                return None;
            }
            let p = ffi::leptris_namespace_uri(ns);
            if p.is_null() {
                return None;
            }
            /* document-owned: BORROW, never free */
            Some(CStr::from_ptr(p).to_string_lossy().into_owned())
        }
    }

    /// The element's namespace prefix as spelled, or undefined.
    pub fn prefix(&self) -> Option<String> {
        unsafe {
            let p = ffi::leptris_element_prefix(self.node as *mut ffi::LeptrisElement);
            if p.is_null() {
                return None;
            }
            Some(CStr::from_ptr(p).to_string_lossy().into_owned())
        }
    }

    /// ALL attribute names, values, and namespace data in ONE
    /// crossing (the engine's batched snapshot, leptris#1689): an
    /// array of {name, value, prefix, uri} — prefix/uri undefined for
    /// no-namespace attributes.
    pub fn attribute_pairs(&self) -> Result<Vec<WasmAttribute>, JsError> {
        let elem = self.node as *mut ffi::LeptrisElement;
        let count = unsafe { ffi::leptris_element_attribute_count(elem) };
        if count == 0 {
            return Ok(Vec::new());
        }
        /* Phase 1: sizing (NULL blobs). */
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
            return Err(JsError::new("leptris attribute snapshot sizing failed"));
        }
        /* Phase 2: read. One retry at the phase-1 capacity (the
         * engine's contract for mid-call mutation). */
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
            if st == 0 {
                /* Lanes are NUL-terminated blobs. A no-namespace
                 * attribute stores SIZE_MAX in its prefix/uri slot
                 * (leptris.h), so offsets[i + 1] is NOT a usable end
                 * bound: read from offsets[i] to the first NUL. */
                let lane = |blob: &[u8], offsets: &[usize], i: usize| -> Result<String, JsError> {
                    crate::guards::lane_str(blob, offsets[i]).map_err(|m| JsError::new(&m))
                };
                let mut out = Vec::with_capacity(count);
                for i in 0..count {
                    let no_ns = uri_offsets[i] == usize::MAX;
                    out.push(WasmAttribute {
                        name: lane(&names, &name_offsets, i)?,
                        value: lane(&values, &value_offsets, i)?,
                        prefix: if no_ns {
                            None
                        } else {
                            Some(lane(&prefixes, &prefix_offsets, i)?)
                        },
                        uri: if no_ns {
                            None
                        } else {
                            Some(lane(&uris, &uri_offsets, i)?)
                        },
                    });
                }
                return Ok(out);
            }
        }
        Err(JsError::new("leptris attribute snapshot failed"))
    }

    /// The parent element as a handle (None at the root, and for
    /// detached nodes). The live-face siblings ride it.
    pub fn parent(&self) -> Option<WasmNode> {
        let parent = unsafe { ffi::leptris_node_parent(self.node) };
        if parent.is_null() {
            return None;
        }
        Some(WasmNode {
            doc: self.doc,
            node: parent as ffi::LeptrisNodeRef,
        })
    }

    /// Detach THIS node from its parent (the live-face removeChild).
    /// The node survives — owned by its document — but no longer has
    /// a parent; the caller keeps the handle to re-attach elsewhere.
    pub fn remove(&self) -> Result<(), JsError> {
        let st = unsafe { ffi::leptris_node_unlink(self.node) };
        if st != ffi::LEPTRIS_OK {
            return Err(JsError::new("leptris unlink failed"));
        }
        Ok(())
    }

    /// Detach every child (the live-face textContent setter's
    /// clear step). The children survive, detached.
    pub fn clear_children(&self) -> Result<(), JsError> {
        let st =
            unsafe { ffi::leptris_element_remove_children(self.node as *mut ffi::LeptrisElement) };
        if st != ffi::LEPTRIS_OK {
            return Err(JsError::new("leptris remove_children failed"));
        }
        Ok(())
    }

    /// Insert `new_node` immediately before this element (the
    /// live-face insertBefore). Both elements stay in the SAME
    /// document.
    pub fn insert_before(&self, new_node: &WasmNode) -> Result<(), JsError> {
        let st = unsafe {
            ffi::leptris_element_insert_before(
                self.node as *mut ffi::LeptrisElement,
                new_node.node as *mut ffi::LeptrisElement,
            )
        };
        if st != ffi::LEPTRIS_OK {
            return Err(JsError::new("leptris insert_before failed"));
        }
        Ok(())
    }

    /// Append an owned node (created via WasmDocument::create_* or
    /// moved from another parent of the SAME document). Returns the
    /// installed handle.
    pub fn add_child(&self, child: WasmNode) -> Result<WasmNode, JsError> {
        if !child.doc.eq(&self.doc) {
            return Err(JsError::new(
                "add_child: cross-document adoption is not served by this face",
            ));
        }
        let mut installed: usize = 0;
        let st = unsafe {
            ffi::leptris_element_add_child_addr_installed(
                self.node as usize,
                child.node as usize,
                &mut installed,
            )
        };
        if st != ffi::LEPTRIS_OK || installed == 0 {
            return Err(JsError::new("leptris add_child failed"));
        }
        Ok(WasmNode {
            doc: self.doc,
            node: installed as ffi::LeptrisNodeRef,
        })
    }

    pub fn ptr(&self) -> usize {
        self.node as usize
    }
}

/// One XPath result: the full processing-model shape — the string
/// value plus the typed view, and for node-sets the node handles in
/// document order.
#[wasm_bindgen]
pub struct WasmXPathResult {
    kind: i32,
    string_value: String,
    boolean: bool,
    number: f64,
    nodes: Vec<WasmNode>,
}

#[wasm_bindgen]
impl WasmXPathResult {
    /// 0 nodeset, 1 boolean, 2 number, 3 string, 4 function item
    /// (the engine's LeptrisXPathResultType — 0-based; #19).
    pub fn kind(&self) -> i32 {
        self.kind
    }
    /// The string-value of the result (every kind).
    #[wasm_bindgen(js_name = stringValue)]
    pub fn string_value(&self) -> String {
        self.string_value.clone()
    }
    /// The boolean value (boolean kind; EBV otherwise per spec).
    pub fn boolean(&self) -> bool {
        self.boolean
    }
    /// The numeric value (number kind; NaN outside the numeric space).
    pub fn number(&self) -> f64 {
        self.number
    }
    /// Node handles for node-set results (document order).
    pub fn nodes(&self) -> Vec<WasmNode> {
        self.nodes.clone()
    }
}

#[wasm_bindgen]
impl WasmDocument {
    /// Evaluate an XPath with the FULL result shape.
    pub fn xpath_full(&self, expression: &str) -> Result<WasmXPathResult, JsError> {
        let cexpr =
            CString::new(expression).map_err(|_| JsError::new("xpath contains a NUL byte"))?;
        let result =
            unsafe { ffi::leptris_xpath_eval(self.raw, std::ptr::null_mut(), cexpr.as_ptr()) };
        if result.is_null() {
            return Err(JsError::new("leptris xpath evaluation failed"));
        }
        unsafe {
            let kind = ffi::leptris_xpath_result_type(result);
            let sv = take_string(ffi::leptris_xpath_result_string(result)).unwrap_or_default();
            let boolean = ffi::leptris_xpath_result_boolean(result) != 0;
            let number = ffi::leptris_xpath_result_number(result);
            let mut nodes = Vec::new();
            if kind == ffi::LEPTRIS_XPATH_NODESET {
                let n = ffi::leptris_xpath_result_count(result);
                let mut handles: Vec<ffi::LeptrisNodeRef> = vec![std::ptr::null_mut(); n];
                let got = ffi::leptris_xpath_result_get_nodes_ex(
                    result,
                    handles.as_mut_ptr(),
                    std::ptr::null_mut(),
                    n,
                );
                handles.truncate(got);
                nodes = handles
                    .into_iter()
                    .map(|node| WasmNode {
                        doc: self.raw,
                        node,
                    })
                    .collect();
            }
            ffi::leptris_xpath_result_free(result);
            Ok(WasmXPathResult {
                kind,
                string_value: sv,
                boolean,
                number,
                nodes,
            })
        }
    }

    /// The document's identity token (the live-face wrappers scope
    /// their maps per document and refuse cross-document adoptions).
    pub fn identity(&self) -> u32 {
        self.raw as u32
    }

    /// The root element as a node handle.
    pub fn root(&self) -> Option<WasmNode> {
        let root = unsafe { ffi::leptris_document_root(self.raw) };
        if root.is_null() {
            return None;
        }
        Some(WasmNode {
            doc: self.raw,
            node: root as ffi::LeptrisNodeRef,
        })
    }

    /// Create a detached element owned by this document.
    pub fn create_element(&self, name: &str) -> Result<WasmNode, JsError> {
        let cname =
            CString::new(name).map_err(|_| JsError::new("element name contains a NUL byte"))?;
        let elem = unsafe {
            ffi::leptris_element_new_with_attributes(
                self.raw,
                cname.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
        if elem.is_null() {
            return Err(JsError::new("leptris create_element failed"));
        }
        Ok(WasmNode {
            doc: self.raw,
            node: elem as ffi::LeptrisNodeRef,
        })
    }

    /// Create a detached text node owned by this document.
    pub fn create_text(&self, text: &str) -> Result<WasmNode, JsError> {
        let ctext = CString::new(text).map_err(|_| JsError::new("text contains a NUL byte"))?;
        let node = unsafe { ffi::leptris_text_node_create(self.raw, ctext.as_ptr()) };
        if node.is_null() {
            return Err(JsError::new("leptris create_text failed"));
        }
        Ok(WasmNode {
            doc: self.raw,
            node,
        })
    }

    /// Create a detached comment node owned by this document.
    pub fn create_comment(&self, text: &str) -> Result<WasmNode, JsError> {
        let ctext = CString::new(text).map_err(|_| JsError::new("comment contains a NUL byte"))?;
        let node = unsafe { ffi::leptris_comment_node_create(self.raw, ctext.as_ptr()) };
        if node.is_null() {
            return Err(JsError::new("leptris create_comment failed"));
        }
        Ok(WasmNode {
            doc: self.raw,
            node,
        })
    }

    /// Create a detached CDATA section node owned by this document.
    pub fn create_cdata(&self, text: &str) -> Result<WasmNode, JsError> {
        let ctext = CString::new(text).map_err(|_| JsError::new("cdata contains a NUL byte"))?;
        let node = unsafe { ffi::leptris_cdata_node_create(self.raw, ctext.as_ptr()) };
        if node.is_null() {
            return Err(JsError::new("leptris create_cdata failed"));
        }
        Ok(WasmNode {
            doc: self.raw,
            node,
        })
    }

    /// Create a detached processing-instruction node owned by this
    /// document. `data` may be empty.
    pub fn create_pi(&self, target: &str, data: &str) -> Result<WasmNode, JsError> {
        let ctarget =
            CString::new(target).map_err(|_| JsError::new("pi target contains a NUL byte"))?;
        let cdata = CString::new(data).map_err(|_| JsError::new("pi data contains a NUL byte"))?;
        let node =
            unsafe { ffi::leptris_pi_node_create(self.raw, ctarget.as_ptr(), cdata.as_ptr()) };
        if node.is_null() {
            return Err(JsError::new("leptris create_pi failed"));
        }
        Ok(WasmNode {
            doc: self.raw,
            node,
        })
    }

    /// Set the document's root element (attaches a detached element).
    pub fn set_root(&self, root: WasmNode) -> Result<(), JsError> {
        let st = unsafe {
            ffi::leptris_document_set_root(self.raw, root.node as *mut ffi::LeptrisElement)
        };
        if st != ffi::LEPTRIS_OK {
            return Err(JsError::new("leptris set_root failed"));
        }
        Ok(())
    }
}

/* ---- #22 slice 2: the data-plane faces ----------------------------
 * Bulk-first rule (moxml-rs#2): cross the boundary once per batch,
 * never per node. `element_rows` walks the subtree RUST-SIDE and
 * returns pre-order element rows in ONE crossing; the cursor is
 * stateless (the caller re-walks skipping `next_cursor` elements),
 * so a budgeted traversal never holds engine-side state. */

/// One pre-order element row. Row contract (pinned by the
/// conformance fixtures, not just the answers): elements only,
/// document pre-order, `depth` 0 = the walked root; `text` is the
/// element's concatenated text ("" when none); `attrs` carries every
/// attribute's {name, value, prefix, uri} in document order.
#[wasm_bindgen]
#[derive(Clone)]
pub struct WasmElementRow {
    depth: usize,
    name: String,
    prefix: Option<String>,
    uri: Option<String>,
    text: String,
    attrs: Vec<WasmAttribute>,
}

#[wasm_bindgen]
impl WasmElementRow {
    #[wasm_bindgen(getter)]
    pub fn depth(&self) -> usize {
        self.depth
    }
    #[wasm_bindgen(getter)]
    pub fn name(&self) -> String {
        self.name.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn prefix(&self) -> Option<String> {
        self.prefix.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn uri(&self) -> Option<String> {
        self.uri.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn text(&self) -> String {
        self.text.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn attrs(&self) -> Vec<WasmAttribute> {
        self.attrs.clone()
    }
}

/// One budgeted batch: the rows, the cursor to resume from, and
/// whether the subtree is exhausted.
#[wasm_bindgen]
#[derive(Clone)]
pub struct WasmRowsBatch {
    rows: Vec<WasmElementRow>,
    next_cursor: usize,
    done: bool,
}

#[wasm_bindgen]
impl WasmRowsBatch {
    #[wasm_bindgen(getter)]
    pub fn rows(&self) -> Vec<WasmElementRow> {
        self.rows.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn next_cursor(&self) -> usize {
        self.next_cursor
    }
    #[wasm_bindgen(getter)]
    pub fn is_done(&self) -> bool {
        self.done
    }
}

/// The budgeted-read faces never left this plain impl block: written
/// with the tier-2 batch (the ask's `attribute(name)` +
/// `element_rows(cursor, budget)`), they were not wasm-exported and
/// so never reached the JS tier. Exported now - the data-plane doc's
/// `visit(doc, ..., budget)` shape is this cursor walk.
#[wasm_bindgen]
impl WasmNode {
    /// Single attribute read (element-kind nodes). Convenience
    /// accessor over the engine's borrow — batched reads go through
    /// `attribute_pairs` / `element_rows` per the data-plane rule.
    pub fn attribute(&self, name: &str) -> Option<String> {
        let cname = CString::new(name).ok()?;
        unsafe {
            let p = ffi::leptris_element_attribute(
                self.node as *mut ffi::LeptrisElement,
                cname.as_ptr(),
            );
            if p.is_null() {
                return None;
            }
            /* document-owned: BORROW, never free */
            Some(CStr::from_ptr(p).to_string_lossy().into_owned())
        }
    }

    /// Pre-order element rows for the subtree, resuming at
    /// `cursor`, collecting at most `budget` rows — ONE boundary
    /// crossing per batch. `cursor` 0 starts at this node; the
    /// batch's `next_cursor` feeds the next call until `is_done`.
    pub fn element_rows(&self, cursor: usize, budget: usize) -> Result<WasmRowsBatch, JsError> {
        if budget == 0 {
            return Err(JsError::new("budget must be > 0"));
        }
        let mut skipped = 0usize;
        let mut rows = Vec::new();
        let mut done = true;
        self.collect_rows(cursor, budget, &mut skipped, &mut rows, &mut done);
        let next_cursor = cursor + rows.len();
        Ok(WasmRowsBatch {
            rows,
            next_cursor,
            done,
        })
    }

    fn collect_rows(
        &self,
        cursor: usize,
        budget: usize,
        skipped: &mut usize,
        rows: &mut Vec<WasmElementRow>,
        done: &mut bool,
    ) {
        /* stateless pre-order: skip `cursor` elements, take `budget`.
         * When the budget fills, the walk CONTINUES in look-ahead
         * mode: `done` stays false only if a further element
         * actually exists (an exact-fit batch reports done=true —
         * the next call yields an empty done batch). */
        let mut stack = vec![(self.clone(), 0usize)];
        let mut remaining = budget;
        while let Some((node, depth)) = stack.pop() {
            if node.kind() == WasmNodeKind::Element {
                if *skipped < cursor {
                    *skipped += 1;
                } else if remaining > 0 {
                    let name = node.name().unwrap_or_default();
                    let prefix = node.prefix();
                    let uri = node.namespace_uri();
                    let text = node.text().unwrap_or_default();
                    let attrs = node.attribute_pairs().unwrap_or_default();
                    rows.push(WasmElementRow {
                        depth,
                        name,
                        prefix,
                        uri,
                        text,
                        attrs,
                    });
                    remaining -= 1;
                } else {
                    /* budget spent; a further element exists */
                    *done = false;
                    return;
                }
            }
            let kids = node.children();
            for kid in kids.iter().rev() {
                stack.push((kid.clone(), depth + 1));
            }
        }
        *done = true;
    }
}

/// Serialize with options (the serialization family's shape knobs):
/// indent (0 = compact) and expand-empty (`<a></a>` instead of
/// `<a/>` — the moxml dataset's committed long form).
#[wasm_bindgen]
pub fn serialize_with_options(
    xml: &str,
    indent: i32,
    expand_empty: bool,
) -> Result<String, JsError> {
    let doc = crate::Document::parse(xml.as_bytes())?;
    crate::serialize_with_options(&doc, indent, false, expand_empty)
        .map_err(|e| JsError::new(&e.to_string()))
}

/// Canonicalize (C14N 1.0/1.1, comments stripped) — the engine's
/// canonical form, the shape the moxml dataset's c14n family pins.
#[wasm_bindgen]
pub fn c14n_canonicalize(xml: &str, version_1_1: bool) -> Result<String, JsError> {
    let doc = crate::Document::parse(xml.as_bytes())?;
    crate::c14n_canonicalize(
        &doc,
        if version_1_1 {
            crate::C14NVersion::V11
        } else {
            crate::C14NVersion::V10
        },
    )
    .map_err(|e| JsError::new(&e.to_string()))
}

// ---- the batched tree reads (the data plane on the engine tier) ------

fn push_pairs(arr: &js_sys::Array, pairs: &[WasmAttribute]) {
    let flat = js_sys::Array::new();
    for attr in pairs {
        // The snapshot's name is already qualified (prefix:local).
        flat.push(&JsValue::from(attr.name.clone()));
        flat.push(&JsValue::from(attr.value.clone()));
    }
    arr.push(&flat);
}

fn element_row_js(
    ordinal: u32,
    parent: Option<u32>,
    depth: u32,
    name: &str,
    ns: Option<&str>,
    pairs: &[WasmAttribute],
    text: &str,
) -> JsValue {
    let arr = js_sys::Array::new();
    arr.push(&JsValue::from(ordinal));
    arr.push(&match parent {
        Some(p) => JsValue::from(p),
        None => JsValue::NULL,
    });
    arr.push(&JsValue::from(depth));
    arr.push(&JsValue::from(name));
    arr.push(&match ns {
        Some(uri) => JsValue::from(uri),
        None => JsValue::NULL,
    });
    push_pairs(&arr, pairs);
    arr.push(&JsValue::from(text));
    arr.into()
}

struct WalkRow {
    ordinal: u32,
    parent: Option<u32>,
    depth: u32,
    name: String,
    ns: Option<String>,
    pairs: Vec<WasmAttribute>,
    text: String,
}

fn walk_element_rows(node: &WasmNode, parent: Option<u32>, depth: u32, rows: &mut Vec<WalkRow>) {
    let local = node.name().unwrap_or_default();
    let name = match node.prefix() {
        Some(p) => format!("{}:{}", p, local),
        None => local,
    };
    let ns = node.namespace_uri();
    let pairs = node.attribute_pairs().unwrap_or_default();
    // The contract's text column: the element's DIRECT character-data
    // children only (Text + CData) — `leptris_element_text` answers the
    // deep subtree text, which is a different face.
    let mut text = String::new();
    for child in node.children() {
        match child.kind() {
            WasmNodeKind::Text | WasmNodeKind::Cdata => {
                text.push_str(&child.text().unwrap_or_default());
            }
            _ => {}
        }
    }
    let ordinal = rows.len() as u32;
    rows.push(WalkRow {
        ordinal,
        parent,
        depth,
        name,
        ns,
        pairs,
        text,
    });
    for child in node.children() {
        if child.kind() == WasmNodeKind::Element {
            walk_element_rows(&child, Some(ordinal), depth + 1, rows);
        }
    }
}

fn node_table_entry(id: u32, parent: Option<u32>, node: &WasmNode) -> JsValue {
    let arr = js_sys::Array::new();
    arr.push(&JsValue::from(id));
    arr.push(&JsValue::from(node.kind() as u32));
    arr.push(&match parent {
        Some(p) => JsValue::from(p),
        None => JsValue::NULL,
    });
    match node.kind() {
        WasmNodeKind::Element => {
            arr.push(&JsValue::from(node.name().unwrap_or_default()));
            arr.push(&JsValue::NULL);
            push_pairs(&arr, &node.attribute_pairs().unwrap_or_default());
        }
        WasmNodeKind::Pi => {
            arr.push(&JsValue::from(node.pi_target().unwrap_or_default()));
            arr.push(&JsValue::from(node.text().unwrap_or_default()));
            arr.push(&JsValue::NULL);
        }
        _ => {
            arr.push(&JsValue::NULL);
            arr.push(&JsValue::from(node.text().unwrap_or_default()));
            arr.push(&JsValue::NULL);
        }
    }
    arr.into()
}

fn walk_node_table(node: &WasmNode, parent: Option<u32>, table: &mut Vec<JsValue>) {
    let id = table.len() as u32;
    table.push(node_table_entry(id, parent, node));
    for child in node.children() {
        walk_node_table(&child, Some(id), table);
    }
}

#[wasm_bindgen]
impl WasmDocument {
    /// The batched element-rows read (the processing model's row
    /// contract, § The data plane): the whole tree as rows in ONE
    /// crossing — [ordinal, parent, depth, qualified_name,
    /// namespace_uri, attr_pairs_flat, text], document order. The
    /// walk runs Rust-side over the engine's batched children +
    /// attribute-snapshot faces; the boundary is crossed once.
    pub fn element_rows(&self) -> Result<Vec<JsValue>, JsError> {
        let mut rows: Vec<WalkRow> = Vec::new();
        if let Some(root) = self.root() {
            walk_element_rows(&root, None, 0, &mut rows);
        }
        Ok(rows
            .into_iter()
            .map(|row| {
                element_row_js(
                    row.ordinal,
                    row.parent,
                    row.depth,
                    &row.name,
                    row.ns.as_deref(),
                    &row.pairs,
                    &row.text,
                )
            })
            .collect())
    }

    /// The full node table for tree-shape consumers (the DOM
    /// bridge): every served node in document order, ONE crossing —
    /// [id, kind, parent, name_or_null, text_or_null, attr_pairs]
    /// where the name column carries the PI target for PI nodes and
    /// attr_pairs is present on elements only.
    pub fn node_table(&self) -> Result<Vec<JsValue>, JsError> {
        let mut table: Vec<JsValue> = Vec::new();
        if let Some(root) = self.root() {
            walk_node_table(&root, None, &mut table);
        }
        Ok(table)
    }
}

/* ---- XSLT face (leptris#2693 / #2684 / #2685) ----------------------
 * Compiled stylesheets, top-level xsl:param overrides, transform-
 * scoped extension functions, XSLT 3.0 streaming with a chunked
 * output sink, and schema-aware compile/source validation. Every
 * transform parses an ephemeral source document and frees it on
 * return (or hands the result document back as a WasmDocument). */

/// A compiled XSLT stylesheet (XSLT 1.0 through 3.0). Owns the engine
/// handle; freed on drop.
#[wasm_bindgen]
pub struct WasmStylesheet {
    raw: *mut ffi::LeptrisXslt,
}

impl Drop for WasmStylesheet {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { ffi::leptris_xslt_free(self.raw) };
        }
    }
}

/// Compile options for the schema-aware XSLT 3.0 lane.
#[wasm_bindgen]
#[derive(Clone)]
pub struct WasmXsltCompileOptions {
    base_uri: String,
    xsd11: bool,
}

#[wasm_bindgen]
impl WasmXsltCompileOptions {
    /// Engine defaults: no base URI, XSD 1.0 dialect.
    #[wasm_bindgen(constructor)]
    pub fn new() -> WasmXsltCompileOptions {
        WasmXsltCompileOptions {
            base_uri: String::new(),
            xsd11: false,
        }
    }

    /// Base URI for relative `schema-location` resolution; empty
    /// string means none.
    #[wasm_bindgen(getter)]
    pub fn base_uri(&self) -> String {
        self.base_uri.clone()
    }

    #[wasm_bindgen(setter)]
    pub fn set_base_uri(&mut self, value: String) {
        self.base_uri = value;
    }

    /// Compile imported schemas in the XSD 1.1 dialect.
    #[wasm_bindgen(getter)]
    pub fn xsd11(&self) -> bool {
        self.xsd11
    }

    #[wasm_bindgen(setter)]
    pub fn set_xsd11(&mut self, value: bool) {
        self.xsd11 = value;
    }
}

impl Default for WasmXsltCompileOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// Options for streaming XSLT 3.0 transforms.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct WasmXsltStreamOptions {
    /// Fail with XTSE3430 unless some `xsl:mode` declares
    /// `streamable="yes"`.
    pub require_streamable: bool,
    /// Output sink flush threshold in bytes (0 = engine default 64 KiB).
    pub output_chunk: u32,
    /// Materialized-subtree capture limit in bytes (0 = engine default
    /// 1 MiB).
    pub capture_limit: u32,
}

#[wasm_bindgen]
impl WasmXsltStreamOptions {
    /// Engine defaults.
    #[wasm_bindgen(constructor)]
    pub fn new() -> WasmXsltStreamOptions {
        WasmXsltStreamOptions {
            require_streamable: false,
            output_chunk: 0,
            capture_limit: 0,
        }
    }
}

impl Default for WasmXsltStreamOptions {
    fn default() -> Self {
        Self::new()
    }
}

fn xslt_last_error_message() -> Option<String> {
    unsafe {
        let p = ffi::leptris_last_error();
        if p.is_null() {
            None
        } else {
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        }
    }
}

fn xslt_failure(what: &str) -> JsError {
    match xslt_last_error_message() {
        Some(m) => JsError::new(&format!("{what}: {m}")),
        None => JsError::new(what),
    }
}

fn errbuf_str(buf: &[c_char]) -> Option<String> {
    if buf.is_empty() || buf[0] == 0 {
        return None;
    }
    let s = unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Parse an XML string into an engine document (caller owns the
/// handle). Parse errors carry the engine's status and message.
fn parse_source_doc(xml: &str) -> Result<*mut ffi::LeptrisDocument, JsError> {
    let mut st: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
    let raw =
        unsafe { ffi::leptris_parse_string(xml.as_ptr() as *const c_char, xml.len(), &mut st) };
    if raw.is_null() {
        return Err(parse_failure(st));
    }
    Ok(raw)
}

fn cstring_trunc(s: &str) -> CString {
    let bytes: Vec<u8> = s.bytes().take_while(|&b| b != 0).collect();
    CString::new(bytes).unwrap_or_default()
}

/// Quote a string value as an XPath 1.0 string literal (the
/// libxslt/moxml convention for top-level `xsl:param` overrides).
fn xpath_string_literal(value: &str) -> String {
    if !value.contains('\'') {
        format!("'{value}'")
    } else if !value.contains('"') {
        format!("\"{value}\"")
    } else {
        let parts: Vec<String> = value.split('\'').map(|part| format!("'{part}'")).collect();
        format!("concat({})", parts.join(", \"'\", "))
    }
}

/// Flatten a JS parameter object into engine name/expression C strings:
/// names are the keys; values are plain strings quoted as XPath string
/// literals.
fn quoted_params(params: &js_sys::Object) -> Result<Vec<CString>, JsError> {
    let mut flat: Vec<CString> = Vec::new();
    let keys = js_sys::Object::keys(params);
    let target: &JsValue = params.as_ref();
    for i in 0..keys.length() {
        let key = keys.get(i);
        let name = key
            .as_string()
            .ok_or_else(|| JsError::new("xslt parameter name must be a string"))?;
        let value = js_sys::Reflect::get(target, &key).map_err(|e| {
            JsError::new(&format!(
                "xslt parameter {name:?} could not be read: {}",
                js_error_text(&e)
            ))
        })?;
        let s = value
            .as_string()
            .ok_or_else(|| JsError::new(&format!("xslt parameter {name:?} must be a string")))?;
        if name.contains('\0') || s.contains('\0') {
            return Err(JsError::new("xslt parameter contains a NUL byte"));
        }
        flat.push(CString::new(name).map_err(|_| JsError::new("NUL in parameter name"))?);
        flat.push(
            CString::new(xpath_string_literal(&s))
                .map_err(|_| JsError::new("NUL in parameter value"))?,
        );
    }
    Ok(flat)
}

fn js_error_text(err: &JsValue) -> String {
    if let Some(e) = err.dyn_ref::<js_sys::Error>() {
        if let Some(m) = e.message().as_string() {
            return m;
        }
    }
    if let Some(s) = err.as_string() {
        return s;
    }
    format!("{err:?}")
}

/// Compile a stylesheet (XSLT 1.0 or 3.0; the engine reads @version).
#[wasm_bindgen]
pub fn compile_xslt(stylesheet: &str) -> Result<WasmStylesheet, JsError> {
    let raw =
        unsafe { ffi::leptris_xslt_parse(stylesheet.as_ptr() as *const c_char, stylesheet.len()) };
    if raw.is_null() {
        return Err(xslt_failure("leptris xslt compile failed"));
    }
    Ok(WasmStylesheet { raw })
}

/// Compile a stylesheet with schema-aware compile options
/// (`base_uri`, XSD 1.1 dialect). Schema documents must be registered
/// first via [`register_file`] under the virtual paths the
/// `schema-location` attributes resolve to.
#[wasm_bindgen]
pub fn compile_xslt_with_options(
    stylesheet: &str,
    options: &WasmXsltCompileOptions,
) -> Result<WasmStylesheet, JsError> {
    let base_uri = options.base_uri();
    let c_base = if base_uri.is_empty() {
        None
    } else {
        Some(
            CString::new(base_uri.as_str())
                .map_err(|_| JsError::new("base_uri contains a NUL byte"))?,
        )
    };
    let c_opts = ffi::LeptrisXsltCompileOptions {
        struct_size: std::mem::size_of::<ffi::LeptrisXsltCompileOptions>(),
        base_uri: c_base.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
        resolve_schema: None,
        schema_user_data: std::ptr::null_mut(),
        flags: if options.xsd11() {
            ffi::LEPTRIS_XSLT_COMPILE_XSD11
        } else {
            0
        },
    };
    let raw = unsafe {
        ffi::leptris_xslt_parse_ex(
            stylesheet.as_ptr() as *const c_char,
            stylesheet.len(),
            &c_opts,
        )
    };
    if raw.is_null() {
        return Err(xslt_failure("leptris xslt compile failed"));
    }
    Ok(WasmStylesheet { raw })
}

/* ---- transform-scoped extension functions ---- */

struct WasmXsltFnState {
    callback: js_sys::Function,
}

unsafe extern "C" fn xslt_js_fn_free(user_data: *mut c_void) {
    if !user_data.is_null() {
        drop(Box::from_raw(user_data as *mut WasmXsltFnState));
    }
}

unsafe fn xslt_js_fn_fail(call: ffi::LeptrisXsltFnCall, code: &str, message: &str) {
    let c_code = cstring_trunc(code);
    let c_message = cstring_trunc(message);
    ffi::leptris_xslt_fn_fail(call, c_code.as_ptr(), c_message.as_ptr());
}

fn invoke_js_fn(call: ffi::LeptrisXsltFnCall, user_data: *mut c_void) -> c_int {
    if user_data.is_null() {
        return 1;
    }
    let state = unsafe { &*(user_data as *const WasmXsltFnState) };
    let n = unsafe { ffi::leptris_xslt_fn_arg_count(call) };
    let args = js_sys::Array::new();
    for i in 0..n {
        let p = unsafe { ffi::leptris_xslt_fn_arg_string(call, i) };
        let s = if p.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
        };
        args.push(&JsValue::from(s));
    }
    let ctx = js_sys::Object::new();
    let pos = unsafe { ffi::leptris_xslt_fn_context_position(call) };
    let size = unsafe { ffi::leptris_xslt_fn_context_size(call) };
    let _ = js_sys::Reflect::set(&ctx, &JsValue::from("position"), &JsValue::from_f64(pos));
    let _ = js_sys::Reflect::set(&ctx, &JsValue::from("size"), &JsValue::from_f64(size));
    match state
        .callback
        .call2(&JsValue::NULL, &args.into(), &ctx.into())
    {
        Ok(v) => {
            if v.is_null() || v.is_undefined() {
                return 0;
            }
            if let Some(s) = v.as_string() {
                let c = cstring_trunc(&s);
                unsafe { ffi::leptris_xslt_fn_return_string(call, c.as_ptr()) };
                return 0;
            }
            if let Some(b) = v.as_bool() {
                unsafe { ffi::leptris_xslt_fn_return_boolean(call, if b { 1 } else { 0 }) };
                return 0;
            }
            if let Some(f) = v.as_f64() {
                unsafe { ffi::leptris_xslt_fn_return_number(call, f) };
                return 0;
            }
            unsafe {
                xslt_js_fn_fail(
                    call,
                    "FOER0000",
                    "extension function must return a string, number, boolean or undefined",
                );
            }
            1
        }
        Err(e) => {
            let msg = js_error_text(&e);
            unsafe { xslt_js_fn_fail(call, "FOER0000", &msg) };
            1
        }
    }
}

unsafe extern "C" fn xslt_js_fn_invoke(
    call: ffi::LeptrisXsltFnCall,
    user_data: *mut c_void,
) -> c_int {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        invoke_js_fn(call, user_data)
    })) {
        Ok(rc) => rc,
        Err(_) => {
            xslt_js_fn_fail(call, "FOER0000", "extension function panicked");
            1
        }
    }
}

/* ---- streaming output sink ---- */

struct SinkCtx {
    /// Non-null: deliver chunks to this JS callback; null: collect.
    sink: *const js_sys::Function,
    collect_chunks: bool,
    bytes: Vec<u8>,
    chunks: Vec<Vec<u8>>,
    error: Option<String>,
}

unsafe extern "C" fn xslt_stream_sink_write(
    user_data: *mut c_void,
    data: *const c_char,
    len: usize,
) -> usize {
    if user_data.is_null() {
        return 0;
    }
    let ctx = &mut *(user_data as *mut SinkCtx);
    let bytes: &[u8] = if len == 0 || data.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(data as *const u8, len)
    };
    if ctx.sink.is_null() {
        if len > 0 {
            if ctx.collect_chunks {
                ctx.chunks.push(bytes.to_vec());
            } else {
                ctx.bytes.extend_from_slice(bytes);
            }
        }
        return len;
    }
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let func = &*(ctx.sink);
        let arr = js_sys::Uint8Array::from(bytes);
        func.call1(&JsValue::NULL, &arr.into())
    }));
    match res {
        Ok(Ok(_)) => len,
        Ok(Err(e)) => {
            ctx.error = Some(js_error_text(&e));
            0
        }
        Err(_) => {
            ctx.error = Some("output sink callback panicked".to_string());
            0
        }
    }
}

fn stream_ffi_options(options: Option<&WasmXsltStreamOptions>) -> ffi::LeptrisXsltStreamOptions {
    let mut out = ffi::LeptrisXsltStreamOptions {
        struct_size: std::mem::size_of::<ffi::LeptrisXsltStreamOptions>(),
        flags: 0,
        output_chunk: 0,
        capture_limit: 0,
    };
    if let Some(o) = options {
        if o.require_streamable {
            out.flags = ffi::LEPTRIS_XSLT_STREAM_REQUIRE_STREAMABLE;
        }
        out.output_chunk = o.output_chunk as usize;
        out.capture_limit = o.capture_limit as usize;
    }
    out
}

#[wasm_bindgen]
impl WasmStylesheet {
    /// Apply the stylesheet to an XML string; returns the serialized
    /// result (top-level text nodes and result fragments preserved).
    pub fn apply_string(&self, xml: &str) -> Result<String, JsError> {
        self.apply_string_with_params_inner(xml, None)
    }

    /// [`WasmStylesheet::apply_string`] with top-level `xsl:param`
    /// overrides. Values are plain strings, bound as XPath string
    /// literals (the moxml/libxslt convention).
    pub fn apply_string_with_params(
        &self,
        xml: &str,
        params: js_sys::Object,
    ) -> Result<String, JsError> {
        self.apply_string_with_params_inner(xml, Some(&params))
    }

    fn apply_string_with_params_inner(
        &self,
        xml: &str,
        params: Option<&js_sys::Object>,
    ) -> Result<String, JsError> {
        let flat = match params {
            Some(p) => quoted_params(p)?,
            None => Vec::new(),
        };
        let doc = parse_source_doc(xml)?;
        let out = if flat.is_empty() {
            unsafe { ffi::leptris_xslt_apply_string(self.raw, doc) }
        } else {
            let ptrs: Vec<*const c_char> = flat.iter().map(|s| s.as_ptr()).collect();
            unsafe {
                ffi::leptris_xslt_apply_string_params(self.raw, doc, ptrs.as_ptr(), flat.len() / 2)
            }
        };
        unsafe { ffi::leptris_document_free(doc) };
        if out.is_null() {
            return Err(xslt_failure("leptris xslt transform failed"));
        }
        unsafe { take_string(out) }
            .map_err(|_| JsError::new("xslt result string materialization failed"))
    }

    /// Apply the stylesheet to a parsed document; returns the result
    /// tree as a new document (source left untouched).
    pub fn apply_doc(&self, doc: &WasmDocument) -> Result<WasmDocument, JsError> {
        self.apply_doc_inner(doc, None)
    }

    /// [`WasmStylesheet::apply_doc`] with top-level param overrides.
    pub fn apply_doc_with_params(
        &self,
        doc: &WasmDocument,
        params: js_sys::Object,
    ) -> Result<WasmDocument, JsError> {
        self.apply_doc_inner(doc, Some(&params))
    }

    fn apply_doc_inner(
        &self,
        doc: &WasmDocument,
        params: Option<&js_sys::Object>,
    ) -> Result<WasmDocument, JsError> {
        let flat = match params {
            Some(p) => quoted_params(p)?,
            None => Vec::new(),
        };
        let out = if flat.is_empty() {
            unsafe { ffi::leptris_xslt_apply(self.raw, doc.raw) }
        } else {
            let ptrs: Vec<*const c_char> = flat.iter().map(|s| s.as_ptr()).collect();
            unsafe {
                ffi::leptris_xslt_apply_params(self.raw, doc.raw, ptrs.as_ptr(), flat.len() / 2)
            }
        };
        if out.is_null() {
            return Err(xslt_failure("leptris xslt transform failed"));
        }
        Ok(WasmDocument { raw: out })
    }

    /// Apply the stylesheet to an XML string and return the result tree
    /// as a document (checks XML output; use `apply_string` for text).
    pub fn apply_to(&self, xml: &str) -> Result<WasmDocument, JsError> {
        let src = WasmDocument {
            raw: parse_source_doc(xml)?,
        };
        self.apply_doc_inner(&src, None)
    }

    /// [`WasmStylesheet::apply_to`] with top-level param overrides.
    pub fn apply_to_with_params(
        &self,
        xml: &str,
        params: js_sys::Object,
    ) -> Result<WasmDocument, JsError> {
        let src = WasmDocument {
            raw: parse_source_doc(xml)?,
        };
        self.apply_doc_inner(&src, Some(&params))
    }

    /// True when this stylesheet is schema-aware (`xsl:import-schema`
    /// or the default mode with `typed="yes"`).
    pub fn is_schema_aware(&self) -> bool {
        unsafe { ffi::leptris_xslt_is_schema_aware(self.raw) != 0 }
    }

    /// Validate a source XML string against the imported schema(s).
    /// Resolves Ok when valid; rejects with the engine diagnostic when
    /// invalid or when the stylesheet imported no schema.
    pub fn validate_source(&self, xml: &str) -> Result<(), JsError> {
        let doc = parse_source_doc(xml)?;
        let res = self.validate_doc_raw(doc);
        unsafe { ffi::leptris_document_free(doc) };
        res
    }

    /// Validate a parsed document against the imported schema(s).
    pub fn validate_source_doc(&self, doc: &WasmDocument) -> Result<(), JsError> {
        self.validate_doc_raw(doc.raw)
    }

    fn validate_doc_raw(&self, doc: *mut ffi::LeptrisDocument) -> Result<(), JsError> {
        let mut errbuf = [0 as c_char; 512];
        let st = unsafe {
            ffi::leptris_xslt_validate_source(self.raw, doc, 0, errbuf.as_mut_ptr(), errbuf.len())
        };
        if st == ffi::LEPTRIS_OK {
            return Ok(());
        }
        let detail = errbuf_str(&errbuf)
            .or_else(xslt_last_error_message)
            .unwrap_or_else(|| format!("status {st}"));
        Err(JsError::new(&format!(
            "leptris xslt source validation failed: {detail}"
        )))
    }

    /// Static streamability check (XSLT 3.0 §19). Resolves Ok when the
    /// stylesheet is streamable; rejects with the XTSE3430 diagnostic.
    pub fn check_streamable(&self) -> Result<(), JsError> {
        let mut errbuf = [0 as c_char; 512];
        let st = unsafe {
            ffi::leptris_xslt_check_streamable(self.raw, errbuf.as_mut_ptr(), errbuf.len())
        };
        if st == ffi::LEPTRIS_OK {
            return Ok(());
        }
        let detail = errbuf_str(&errbuf)
            .or_else(xslt_last_error_message)
            .unwrap_or_else(|| format!("status {st}"));
        Err(JsError::new(&format!(
            "leptris xslt streamability check failed: {detail}"
        )))
    }

    fn stream_collect(
        &self,
        xml: &str,
        options: Option<&WasmXsltStreamOptions>,
        sink: *const js_sys::Function,
        collect_chunks: bool,
    ) -> Result<(Vec<u8>, Vec<Vec<u8>>), JsError> {
        let c_opts = stream_ffi_options(options);
        let mut ctx = SinkCtx {
            sink,
            collect_chunks,
            bytes: Vec::new(),
            chunks: Vec::new(),
            error: None,
        };
        let out = ffi::LeptrisXsltOutputStream {
            write: Some(xslt_stream_sink_write),
            user_data: (&mut ctx as *mut SinkCtx) as *mut c_void,
        };
        let mut errbuf = [0 as c_char; 512];
        let st = unsafe {
            ffi::leptris_xslt_apply_stream(
                self.raw,
                xml.as_ptr() as *const c_char,
                xml.len(),
                &out,
                &c_opts,
                errbuf.as_mut_ptr(),
                errbuf.len(),
            )
        };
        if let Some(msg) = ctx.error.take() {
            return Err(JsError::new(&format!(
                "leptris xslt stream sink failed: {msg}"
            )));
        }
        if st != ffi::LEPTRIS_OK {
            let detail = errbuf_str(&errbuf)
                .or_else(xslt_last_error_message)
                .unwrap_or_else(|| format!("status {st}"));
            return Err(JsError::new(&format!(
                "leptris xslt stream transform failed: {detail}"
            )));
        }
        Ok((
            std::mem::take(&mut ctx.bytes),
            std::mem::take(&mut ctx.chunks),
        ))
    }

    /// Apply the stylesheet in streaming mode (XSLT 3.0 §19) with the
    /// engine default options; returns the serialized result.
    pub fn apply_stream(&self, xml: &str) -> Result<String, JsError> {
        let (bytes, _) = self.stream_collect(xml, None, std::ptr::null(), false)?;
        String::from_utf8(bytes)
            .map_err(|_| JsError::new("leptris xslt stream output is not UTF-8"))
    }

    /// [`WasmStylesheet::apply_stream`] with explicit stream options.
    pub fn apply_stream_with_options(
        &self,
        xml: &str,
        options: &WasmXsltStreamOptions,
    ) -> Result<String, JsError> {
        let (bytes, _) = self.stream_collect(xml, Some(options), std::ptr::null(), false)?;
        String::from_utf8(bytes)
            .map_err(|_| JsError::new("leptris xslt stream output is not UTF-8"))
    }

    /// Apply the stylesheet in streaming mode and deliver the result
    /// to `sink` as consecutive `Uint8Array` chunks (sized by
    /// `output_chunk`). A JS exception thrown by the sink aborts the
    /// transform and is rethrown as this call's error.
    pub fn apply_stream_to_sink(
        &self,
        xml: &str,
        options: &WasmXsltStreamOptions,
        sink: js_sys::Function,
    ) -> Result<(), JsError> {
        let sink_ptr: *const js_sys::Function = &sink;
        self.stream_collect(xml, Some(options), sink_ptr, false)?;
        Ok(())
    }

    /// Register a transform-scoped extension function (callable from
    /// XSLT select expressions, predicates, AVTs and match patterns).
    ///
    /// Resolution is by namespace URI + local name: a prefixed call
    /// `prefix:local(...)` resolves `prefix` through the stylesheet's
    /// in-scope bindings and matches `(ns_uri, local_name)`. The JS
    /// `callback` receives `(args, context)`: `args` is the array of
    /// stringified XPath arguments; `context` carries the 1-based
    /// `position` and the focus `size`. A returned string (or number /
    /// boolean) is the XPath result; `undefined` yields the empty
    /// string. A thrown exception or an unsupported return value fails
    /// the transform through the XPath error channel (catchable by
    /// `xsl:try`).
    pub fn register_function(
        &mut self,
        ns_uri: String,
        local_name: String,
        min_args: i32,
        max_args: i32,
        callback: js_sys::Function,
    ) -> Result<(), JsError> {
        let c_ns = CString::new(ns_uri.as_str())
            .map_err(|_| JsError::new("ns_uri contains a NUL byte"))?;
        let c_local = CString::new(local_name.as_str())
            .map_err(|_| JsError::new("local_name contains a NUL byte"))?;
        let state = Box::into_raw(Box::new(WasmXsltFnState { callback }));
        let hooks = ffi::LeptrisXsltFnHooks {
            struct_size: std::mem::size_of::<ffi::LeptrisXsltFnHooks>(),
            free_user_data: Some(xslt_js_fn_free),
            init_state: None,
            free_state: None,
            flags: 0,
        };
        let ns_ptr = if ns_uri.is_empty() {
            std::ptr::null()
        } else {
            c_ns.as_ptr()
        };
        let st = unsafe {
            ffi::leptris_xslt_register_function_ex(
                self.raw,
                ns_ptr,
                c_local.as_ptr(),
                min_args,
                max_args,
                Some(xslt_js_fn_invoke),
                state as *mut c_void,
                &hooks,
            )
        };
        if st != ffi::LEPTRIS_OK {
            unsafe { drop(Box::from_raw(state)) };
            let detail = xslt_last_error_message().unwrap_or_else(|| format!("status {st}"));
            return Err(JsError::new(&format!(
                "leptris xslt register_function failed: {detail}"
            )));
        }
        Ok(())
    }

    /// Remove a transform-scoped extension function registration.
    pub fn unregister_function(
        &mut self,
        ns_uri: String,
        local_name: String,
    ) -> Result<(), JsError> {
        let c_ns = CString::new(ns_uri.as_str())
            .map_err(|_| JsError::new("ns_uri contains a NUL byte"))?;
        let c_local = CString::new(local_name.as_str())
            .map_err(|_| JsError::new("local_name contains a NUL byte"))?;
        let ns_ptr = if ns_uri.is_empty() {
            std::ptr::null()
        } else {
            c_ns.as_ptr()
        };
        let st =
            unsafe { ffi::leptris_xslt_unregister_function(self.raw, ns_ptr, c_local.as_ptr()) };
        if st != ffi::LEPTRIS_OK {
            let detail = xslt_last_error_message().unwrap_or_else(|| format!("status {st}"));
            return Err(JsError::new(&format!(
                "leptris xslt unregister_function failed: {detail}"
            )));
        }
        Ok(())
    }
}
