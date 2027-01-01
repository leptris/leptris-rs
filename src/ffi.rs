//! Raw FFI declarations mirroring the public headers
//! (`src/include/leptris/`). Hand-maintained like the Python and
//! Ruby mirrors — the FFI drift gate keeps the surface in check.
//!
//! Strings returned as `*const c_char` from document-taking
//! accessors are document-owned and live until `leptris_document_free`.

#![allow(non_camel_case_types)]
// The mirror declares the full public contract, not just what the
// wrappers currently use — unused decls are intentional.
#![allow(dead_code)]

use std::os::raw::{c_char, c_int, c_uint, c_void};

pub type LeptrisStatus = c_int;

pub const LEPTRIS_OK: c_int = 0;
pub const LEPTRIS_ERROR_MEMORY: c_int = -1;
pub const LEPTRIS_ERROR_PARSE: c_int = -2;
pub const LEPTRIS_ERROR_XPATH: c_int = -3;
pub const LEPTRIS_ERROR_NULL_ARG: c_int = -4;
pub const LEPTRIS_ERROR_INVALID_ARG: c_int = -5;
pub const LEPTRIS_ERROR_NOT_FOUND: c_int = -6;
pub const LEPTRIS_ERROR_IO: c_int = -7;
pub const LEPTRIS_ERROR_NOT_IMPLEMENTED: c_int = -8;
pub const LEPTRIS_ERROR_NOT_SUPPORTED: c_int = -9;

/* Opaque handles */
#[repr(C)]
pub struct LeptrisDocument {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisElement {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisNode {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisAttribute {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisXPathResult {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisSAXParser {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisXsdSchema {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisSerializeOptions {
    _private: [u8; 0],
}
/// The frozen serialize options, TRANSPARENT (leptris/types.h
/// LeptrisSerializeOptions — the ABI is size-pinned in the header).
/// The opaque sibling above stays for the null-default callers.
#[repr(C)]
pub struct LeptrisSerializeOptionsFull {
    pub indent: c_int,
    pub xml_declaration: c_int,
    pub encoding: *const c_char,
}
/// The post-1.9.x serialization extensions (leptris/types.h
/// LeptrisSerializeExtOptions — rides the size-aware entry; the
/// header struct may grow, callers pass their compile-time size).
#[repr(C)]
pub struct LeptrisSerializeExtOptions {
    pub indent_text: c_int,
    pub indent_unit: *const c_char,
    pub expand_empty: c_int,
    pub html_method: c_int,
    pub indent_html: c_int,
}
#[repr(C)]
pub struct LeptrisNamespace {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisDoctype {
    _private: [u8; 0],
}
/// The capability descriptor (leptris#1905): `leptris_capabilities()`
/// returns this by value — bits append per the engine's contract.
#[repr(C)]
pub struct LeptrisCapabilities {
    pub caps: u64,
    pub descriptor_version: u32,
}

/* Public enums (values per include/leptris/types.h and xpath.h). */
pub type LeptrisNodeKind = c_int;
pub const LEPTRIS_NODE_TYPE_ELEMENT: c_int = 0;
pub const LEPTRIS_NODE_TYPE_TEXT: c_int = 1;
pub const LEPTRIS_NODE_TYPE_COMMENT: c_int = 2;
pub const LEPTRIS_NODE_TYPE_CDATA: c_int = 3;
pub const LEPTRIS_NODE_TYPE_PI: c_int = 4;
pub const LEPTRIS_NODE_TYPE_DOCTYPE: c_int = 5;
pub const LEPTRIS_NODE_TYPE_ATTRIBUTE: c_int = 6;

pub type LeptrisXPathNodeKind = c_int;
pub const LEPTRIS_XPATH_NODE_ELEMENT: c_int = 0;
pub const LEPTRIS_XPATH_NODE_ATTRIBUTE: c_int = 1;
pub const LEPTRIS_XPATH_NODE_TEXT: c_int = 2;
pub const LEPTRIS_XPATH_NODE_OTHER: c_int = 3;

pub type LeptrisXPathResultType = c_int;
pub const LEPTRIS_XPATH_NODESET: c_int = 0;
pub const LEPTRIS_XPATH_BOOLEAN: c_int = 1;
pub const LEPTRIS_XPATH_NUMBER: c_int = 2;
pub const LEPTRIS_XPATH_STRING: c_int = 3;

/* C14N types (include/leptris/types.h). */
pub type LeptrisC14NMode = c_int;
pub const LEPTRIS_C14N_MODE_CANONICAL: c_int = 0;
pub const LEPTRIS_C14N_MODE_EXCLUSIVE: c_int = 1;

/// Node kinds reported to a `leptris_c14n_canonicalize_nodeset`
/// visibility callback (issue #2499).
pub type LeptrisC14nNodeKind = c_int;
pub const LEPTRIS_C14N_NODE_ELEMENT: c_int = 0;
pub const LEPTRIS_C14N_NODE_ATTRIBUTE: c_int = 1;
pub const LEPTRIS_C14N_NODE_TEXT: c_int = 2;
pub const LEPTRIS_C14N_NODE_COMMENT: c_int = 3;
pub const LEPTRIS_C14N_NODE_PI: c_int = 4;
pub const LEPTRIS_C14N_NODE_NAMESPACE: c_int = 5;

/// Visibility callback for `leptris_c14n_canonicalize_nodeset`:
/// return non-zero to include the node, 0 to omit it.
pub type LeptrisC14nNodeFilterFn = Option<
    unsafe extern "C" fn(
        kind: LeptrisC14nNodeKind,
        node: *const c_void,
        namespace_prefix: *const c_char,
        user_data: *mut c_void,
    ) -> c_int,
>;

extern "C" {
    /* Document / parse */
    pub fn leptris_version_components(major: *mut c_int, minor: *mut c_int, patch: *mut c_int);
    pub fn leptris_parse_string(
        xml: *const c_char,
        length: usize,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisDocument;
    pub fn leptris_document_free(doc: *mut LeptrisDocument);
    pub fn leptris_document_root(doc: *mut LeptrisDocument) -> *mut LeptrisElement;
    pub fn leptris_document_serialize(
        doc: *mut LeptrisDocument,
        options: *mut LeptrisSerializeOptions, /* NULL = defaults */
    ) -> *mut c_char;
    pub fn leptris_document_serialize_html(
        doc: *mut LeptrisDocument,
        options: *const LeptrisSerializeOptionsFull, /* NULL = defaults */
    ) -> *mut c_char;

    /* Element */
    pub fn leptris_element_name(elem: *mut LeptrisElement) -> *const c_char;
    pub fn leptris_element_text(elem: *mut LeptrisElement) -> *const c_char;
    pub fn leptris_text_node_get_content(node: LeptrisNodeRef) -> *mut c_char;
    pub fn leptris_text_node_set_content(
        node: LeptrisNodeRef,
        content: *const c_char,
    ) -> LeptrisStatus;
    pub fn leptris_comment_node_set_content(
        node: LeptrisNodeRef,
        content: *const c_char,
    ) -> LeptrisStatus;
    pub fn leptris_cdata_node_set_content(
        node: LeptrisNodeRef,
        content: *const c_char,
    ) -> LeptrisStatus;
    pub fn leptris_comment_node_get_content(node: LeptrisNodeRef) -> *const c_char;
    pub fn leptris_cdata_node_get_content(node: LeptrisNodeRef) -> *const c_char;
    pub fn leptris_pi_node_get_target(node: LeptrisNodeRef) -> *const c_char;
    pub fn leptris_pi_node_get_data(node: LeptrisNodeRef) -> *const c_char;
    pub fn leptris_element_child_count(elem: *mut LeptrisElement) -> usize;
    pub fn leptris_element_first_child(
        elem: *mut LeptrisElement,
        name: *const c_char,
    ) -> *mut LeptrisElement;
    pub fn leptris_element_first_child_any(elem: *mut LeptrisElement) -> *mut LeptrisElement;
    pub fn leptris_element_next_sibling_any(elem: *mut LeptrisElement) -> *mut LeptrisElement;

    /* Attribute iteration (v1.1.0 linked-list face) */
    pub fn leptris_element_first_attribute(elem: *mut LeptrisElement) -> *mut LeptrisAttribute;
    pub fn leptris_attribute_next(attr: *mut LeptrisAttribute) -> *mut LeptrisAttribute;
    pub fn leptris_attribute_get_name(attr: *mut LeptrisAttribute) -> *const c_char;
    pub fn leptris_attribute_get_value(
        elem: *mut LeptrisElement,
        attr: *mut LeptrisAttribute,
    ) -> *const c_char;
    pub fn leptris_attribute_prefix(attr: *mut LeptrisAttribute) -> *const c_char;
    pub fn leptris_attribute_namespace_uri(attr: *mut LeptrisAttribute) -> *const c_char;

    /* XPath */
    pub fn leptris_xpath_eval(
        doc: *mut LeptrisDocument,
        context: *mut LeptrisElement,
        expression: *const c_char,
    ) -> *mut LeptrisXPathResult;
    pub fn leptris_xpath_result_type(result: *mut LeptrisXPathResult) -> LeptrisXPathResultType;
    pub fn leptris_xpath_result_count(result: *mut LeptrisXPathResult) -> usize;
    pub fn leptris_xpath_result_get(
        result: *mut LeptrisXPathResult,
        index: usize,
    ) -> *mut LeptrisElement;
    pub fn leptris_xpath_result_get_node(
        result: *mut LeptrisXPathResult,
        index: usize,
    ) -> *mut LeptrisNode;
    pub fn leptris_xpath_result_node_kind(
        result: *mut LeptrisXPathResult,
        index: usize,
    ) -> LeptrisXPathNodeKind;
    pub fn leptris_xpath_result_node_name(
        result: *mut LeptrisXPathResult,
        index: usize,
    ) -> *const c_char;
    pub fn leptris_xpath_result_node_value(
        result: *mut LeptrisXPathResult,
        index: usize,
    ) -> *const c_char;
    pub fn leptris_xpath_result_number(result: *mut LeptrisXPathResult) -> f64;
    pub fn leptris_xpath_result_string(result: *mut LeptrisXPathResult) -> *mut c_char;
    pub fn leptris_xpath_result_free(result: *mut LeptrisXPathResult);
    pub fn leptris_free_string(s: *mut c_char);
    pub fn leptris_document_serialize_ext_sized(
        doc: *mut LeptrisDocument,
        options: *const LeptrisSerializeOptionsFull,
        ext: *const LeptrisSerializeExtOptions,
        ext_size: usize,
    ) -> *mut c_char;
    pub fn leptris_c14n_canonicalize(
        doc: *mut LeptrisDocument,
        version: c_int,
        flags: c_int,
    ) -> *mut c_char;
    pub fn leptris_c14n_canonicalize_ex(
        doc: *mut LeptrisDocument,
        version: c_int,
        mode: LeptrisC14NMode,
        inclusive_ns_prefixes: *const *const c_char,
        with_comments: c_int,
    ) -> *mut c_char;
    pub fn leptris_c14n_canonicalize_nodeset(
        doc: *mut LeptrisDocument,
        version: c_int,
        mode: LeptrisC14NMode,
        inclusive_ns_prefixes: *const *const c_char,
        with_comments: c_int,
        visible: LeptrisC14nNodeFilterFn,
        user_data: *mut c_void,
    ) -> *mut c_char;

    /* ---- HTML faces (leptris/html.h — rs#91). Both engines share
     * the tolerant tokenizer and the one DOM; leptris_parse_html_string
     * is the WHATWG-conformant entry (full implied-head set, foster
     * parenting, adoption agency), leptris_parse_html4_string the
     * libxml2/Nokogiri compatibility lane (leading script/style stay
     * in body, no implied tbody). The flags entry rides the engine's
     * per-call parse options (leptris#1771 — the parse-lint bit). */
    pub fn leptris_parse_html_string(
        html: *const c_char,
        len: usize,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisDocument;
    pub fn leptris_parse_html4_string(
        html: *const c_char,
        len: usize,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisDocument;
    pub fn leptris_parse_html_string_flags(
        buf: *const c_char,
        len: usize,
        flags: c_int,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisDocument;

    /* XSD (leptris#1900 wasm face; the full mirror lives in the
     * hand-maintained surface above once native wrappers adopt it). */
    pub fn leptris_xsd_compile(
        xsd: *const c_char,
        len: usize,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisXsdSchema;
    pub fn leptris_xsd_validate(schema: *mut LeptrisXsdSchema, doc: *mut LeptrisDocument) -> c_int;
    pub fn leptris_xsd_error(schema: *mut LeptrisXsdSchema) -> *const c_char;
    pub fn leptris_xsd_error_count(schema: *mut LeptrisXsdSchema) -> usize;
    pub fn leptris_xsd_error_at(schema: *mut LeptrisXsdSchema, i: usize) -> *const c_char;
    pub fn leptris_xsd_free(schema: *mut LeptrisXsdSchema);

    /* Tier-2 wasm faces (leptris-rs#22): everything below is served
     * by existing engine ABI — this block binds it for the wasm
     * face. The full mirror joins the hand-maintained surface when
     * native wrappers adopt these. */
    pub fn leptris_element_namespace(elem: *mut LeptrisElement) -> *mut LeptrisNamespace;
    pub fn leptris_namespace_uri(ns: *mut LeptrisNamespace) -> *const c_char;
    pub fn leptris_element_prefix(elem: *mut LeptrisElement) -> *const c_char;
    pub fn leptris_element_attribute(
        elem: *mut LeptrisElement,
        name: *const c_char,
    ) -> *const c_char;
    pub fn leptris_element_attribute_count(elem: *mut LeptrisElement) -> usize;
    pub fn leptris_element_attributes_snapshot(
        elem: *mut LeptrisElement,
        names: *mut c_char,
        names_cap: usize,
        name_offsets: *mut usize,
        values: *mut c_char,
        values_cap: usize,
        value_offsets: *mut usize,
        ns_prefixes: *mut c_char,
        prefixes_cap: usize,
        prefix_offsets: *mut usize,
        ns_uris: *mut c_char,
        uris_cap: usize,
        uri_offsets: *mut usize,
    ) -> usize;
    pub fn leptris_xsd_compile_set(
        paths: *const *const c_char,
        count: usize,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisXsdSchema;
    pub fn leptris_capabilities() -> LeptrisCapabilities;

    /* Errors */
    pub fn leptris_error_message(status: LeptrisStatus) -> *const c_char;

    /* SAX */
    pub fn leptris_sax_parse(
        xml: *const c_char,
        len: usize,
        handler: *mut LeptrisSAXHandler,
        user_data: *mut core::ffi::c_void,
    ) -> c_int;
    pub fn leptris_sax_parser_create(
        handler: *mut LeptrisSAXHandler,
        user_data: *mut core::ffi::c_void,
    ) -> *mut LeptrisSAXParser;
    pub fn leptris_sax_parser_feed(
        parser: *mut LeptrisSAXParser,
        xml: *const c_char,
        len: usize,
        is_final: c_int,
    ) -> c_int;
    pub fn leptris_sax_parser_free(parser: *mut LeptrisSAXParser);
    pub fn leptris_sax_parser_set_streaming(
        parser: *mut LeptrisSAXParser,
        streaming: c_int,
    ) -> c_int;
    pub fn leptris_sax_parser_set_one_shot(parser: *mut LeptrisSAXParser, one_shot: c_int);
    pub fn leptris_sax_parser_set_skip_flags(parser: *mut LeptrisSAXParser, flags: c_uint);
}

/// Field order must match `struct LeptrisSAXHandler` in
/// `include/leptris/sax/sax.h` exactly.
#[repr(C)]
pub struct LeptrisSAXHandler {
    pub start_document: Option<unsafe extern "C" fn(user_data: *mut core::ffi::c_void)>,
    pub end_document: Option<unsafe extern "C" fn(user_data: *mut core::ffi::c_void)>,
    pub start_element: Option<
        unsafe extern "C" fn(
            user_data: *mut core::ffi::c_void,
            name: *const c_char,
            attrs: *const *const c_char,
        ),
    >,
    pub end_element:
        Option<unsafe extern "C" fn(user_data: *mut core::ffi::c_void, name: *const c_char)>,
    pub characters: Option<
        unsafe extern "C" fn(user_data: *mut core::ffi::c_void, text: *const c_char, len: usize),
    >,
    pub comment:
        Option<unsafe extern "C" fn(user_data: *mut core::ffi::c_void, comment: *const c_char)>,
    pub cdata:
        Option<unsafe extern "C" fn(user_data: *mut core::ffi::c_void, cdata: *const c_char)>,
    pub processing_instruction: Option<
        unsafe extern "C" fn(
            user_data: *mut core::ffi::c_void,
            target: *const c_char,
            data: *const c_char,
        ),
    >,
    pub start_prefix_mapping: Option<
        unsafe extern "C" fn(
            user_data: *mut core::ffi::c_void,
            prefix: *const c_char,
            uri: *const c_char,
        ),
    >,
    pub end_prefix_mapping:
        Option<unsafe extern "C" fn(user_data: *mut core::ffi::c_void, prefix: *const c_char)>,
    pub error: Option<
        unsafe extern "C" fn(
            user_data: *mut core::ffi::c_void,
            message: *const c_char,
            line: c_int,
            column: c_int,
        ),
    >,
}

// The C ABI shape is pinned here: eleven pointer-sized callback slots
// in the header's declaration order (`sax.h` `struct LeptrisSAXHandler`).
const _: () = {
    let ptr = std::mem::size_of::<usize>();
    assert!(std::mem::size_of::<LeptrisSAXHandler>() == 11 * ptr);
    assert!(std::mem::align_of::<LeptrisSAXHandler>() == std::mem::align_of::<usize>());
    assert!(std::mem::offset_of!(LeptrisSAXHandler, start_document) == 0);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, end_document) == ptr);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, start_element) == 2 * ptr);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, end_element) == 3 * ptr);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, characters) == 4 * ptr);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, comment) == 5 * ptr);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, cdata) == 6 * ptr);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, processing_instruction) == 7 * ptr);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, start_prefix_mapping) == 8 * ptr);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, end_prefix_mapping) == 9 * ptr);
    assert!(std::mem::offset_of!(LeptrisSAXHandler, error) == 10 * ptr);
};
pub type LeptrisNodeRef = *mut LeptrisNode;

/* ---- node reads (#15 face 1) — the mirror already carries
 * element_text; node_get_type + the mixed-children face are new */
extern "C" {
    pub fn leptris_node_get_type(node: LeptrisNodeRef) -> c_int;
    pub fn leptris_node_unlink(node: LeptrisNodeRef) -> LeptrisStatus;
    pub fn leptris_node_parent(node: LeptrisNodeRef) -> *mut LeptrisElement;
    pub fn leptris_node_as_element(node: LeptrisNodeRef) -> *mut LeptrisElement;
    pub fn leptris_element_insert_before(
        sibling: *mut LeptrisElement,
        new_node: *mut LeptrisElement,
    ) -> LeptrisStatus;
    pub fn leptris_element_insert_after(
        sibling: *mut LeptrisElement,
        new_node: *mut LeptrisElement,
    ) -> LeptrisStatus;
    pub fn leptris_element_remove_children(elem: *mut LeptrisElement) -> LeptrisStatus;
    pub fn leptris_node_children(
        parent: LeptrisNodeRef,
        out_nodes: *mut LeptrisNodeRef,
        max_count: usize,
    ) -> usize;
    pub fn leptris_element_first_child_element(elem: *mut LeptrisElement) -> *mut LeptrisElement;
}

/* ---- xpath result shapes (#15 face 2) — get_nodes_ex is the one
 * the mirror lacked (node_kind/name/value/boolean/number exist) */
extern "C" {
    pub fn leptris_xpath_result_get_nodes_ex(
        result: *mut LeptrisXPathResult,
        out_nodes: *mut LeptrisNodeRef,
        out_kinds: *mut c_int,
        max_count: usize,
    ) -> usize;
    pub fn leptris_xpath_result_boolean(result: *mut LeptrisXPathResult) -> c_int;
}

/* ---- write face (#15 face 3) ---- */
extern "C" {
    pub fn leptris_element_new_with_attributes(
        doc: *mut LeptrisDocument,
        name: *const c_char,
        attr_names: *const *const c_char,
        attr_values: *const *const c_char,
        attr_count: usize,
    ) -> *mut LeptrisElement;
    pub fn leptris_text_node_create(
        doc: *mut LeptrisDocument,
        content: *const c_char,
    ) -> LeptrisNodeRef;
    pub fn leptris_element_set_attribute(
        elem: *mut LeptrisElement,
        name: *const c_char,
        value: *const c_char,
    ) -> c_int;
    pub fn leptris_element_add_child_addr_installed(
        parent_addr: usize,
        child_addr: usize,
        installed_addr: *mut usize,
    ) -> c_int;
    pub fn leptris_document_set_root(doc: *mut LeptrisDocument, elem: *mut LeptrisElement)
        -> c_int;
    pub fn leptris_document_add_pi(
        doc: *mut LeptrisDocument,
        target: *const c_char,
        data: *const c_char,
    ) -> LeptrisNodeRef;
    pub fn leptris_document_append_pi(
        doc: *mut LeptrisDocument,
        target: *const c_char,
        data: *const c_char,
    ) -> LeptrisNodeRef;
    pub fn leptris_document_add_comment(
        doc: *mut LeptrisDocument,
        content: *const c_char,
    ) -> LeptrisNodeRef;
    pub fn leptris_document_add_comment_before_root(
        doc: *mut LeptrisDocument,
        content: *const c_char,
    ) -> LeptrisNodeRef;
    pub fn leptris_document_remove_child(
        doc: *mut LeptrisDocument,
        node: LeptrisNodeRef,
    ) -> LeptrisStatus;
}

/* ---- wasm codec faces (moxml-ts#9): comment/cdata/PI creation,
 * attribute removal, per-call parse options, parse-error position.
 * All served by the engine's public header (src/include/leptris.h,
 * leptris/types.h, leptris/error.h). */
extern "C" {
    pub fn leptris_comment_node_create(
        doc: *mut LeptrisDocument,
        content: *const c_char,
    ) -> LeptrisNodeRef;
    pub fn leptris_cdata_node_create(
        doc: *mut LeptrisDocument,
        content: *const c_char,
    ) -> LeptrisNodeRef;
    pub fn leptris_pi_node_create(
        doc: *mut LeptrisDocument,
        target: *const c_char,
        data: *const c_char,
    ) -> LeptrisNodeRef;
    pub fn leptris_entity_ref_node_name(node: LeptrisNodeRef) -> *const c_char;
    pub fn leptris_element_remove_attribute(
        elem: *mut LeptrisElement,
        name: *const c_char,
    ) -> LeptrisStatus;
    pub fn leptris_parse_string_ex(
        xml: *const c_char,
        length: usize,
        options: *const LeptrisParseOptions,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisDocument;
    pub fn leptris_last_error() -> *const c_char;
    pub fn leptris_last_error_position(line: *mut c_int, column: *mut c_int);
}

/// Mirror of `LeptrisParseOptions` (leptris/types.h). `flags` is the
/// `LeptrisParseFlags` bitset (an enum, int-sized in the C ABI).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LeptrisParseOptions {
    pub flags: c_int,
    /// -1 keep thread default, 0 lenient, 1 strict W3C.
    pub strict_mode: c_int,
    /// 0 = engine default (256), >0 = cap.
    pub max_depth: c_int,
    /// Non-zero: a failed parse yields an empty document.
    pub recover: c_int,
    /// Total expansion budget (size_t). Zero selects the engine default.
    pub max_entity_expansion: usize,
}

/* ---- native safe-API faces (leptris-rs#98) — the wasmface's
 * namespace/node/mutation symbols exposed for the native wrappers.
 * All mirror src/include/leptris.h. */
extern "C" {
    pub fn leptris_document_create() -> *mut LeptrisDocument;
    pub fn leptris_document_first_child(doc: *mut LeptrisDocument) -> LeptrisNodeRef;
    pub fn leptris_document_internal_subset(doc: *mut LeptrisDocument) -> *mut LeptrisDoctype;
    pub fn leptris_node_first_child(node: LeptrisNodeRef) -> LeptrisNodeRef;
    pub fn leptris_node_next_sibling(node: LeptrisNodeRef) -> LeptrisNodeRef;
    pub fn leptris_element_expanded_name(
        elem: *mut LeptrisElement,
        local_name: *mut *const c_char,
        prefix: *mut *const c_char,
        namespace_uri: *mut *const c_char,
    );
    pub fn leptris_element_namespace_count(elem: *mut LeptrisElement) -> usize;
    pub fn leptris_element_namespace_decl_prefix(
        elem: *mut LeptrisElement,
        index: usize,
    ) -> *const c_char;
    pub fn leptris_element_namespace_decl_uri(
        elem: *mut LeptrisElement,
        index: usize,
    ) -> *const c_char;
    pub fn leptris_element_add_namespace_definition(
        elem: *mut LeptrisElement,
        prefix: *const c_char,
        href: *const c_char,
    ) -> LeptrisStatus;
    pub fn leptris_element_set_namespace(
        elem: *mut LeptrisElement,
        uri: *const c_char,
    ) -> LeptrisStatus;
}

/* ---- validation / transform / diff / descriptor faces (rs#151) ----
 * Mirrors the rest of the public headers: schematron + diff + the
 * XSD structured report from src/include/leptris.h (1.10.18),
 * leptris/xquery/xquery.h, and leptris/descriptor.h. */

#[repr(C)]
pub struct LeptrisSchematron {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisXslt {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisXQuery {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisDiff {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisPlan {
    _private: [u8; 0],
}
#[repr(C)]
pub struct LeptrisPlanResult {
    _private: [u8; 0],
}

/* XSLT 3.0 schema-aware compile options + transform-scoped extension
 * functions (leptris.h, engine v1.10.35: #2685/#2693). */
#[repr(C)]
pub struct leptris_xslt_fn_call {
    _private: [u8; 0],
}
/// Opaque per-invocation view passed to a [`LeptrisXsltFnCallback`].
pub type LeptrisXsltFnCall = *mut leptris_xslt_fn_call;

/// Schema resolver callback for `xsl:import-schema`: return 1 with a
/// newly-allocated buffer (engine-freed) in `*out_bytes`/`*out_len`.
pub type LeptrisSchemaResolver = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        location: *const c_char,
        base_uri: *const c_char,
        out_bytes: *mut *mut c_char,
        out_len: *mut usize,
    ) -> c_int,
>;

/// Compile options for `leptris_xslt_parse_ex` / `_parse_file_ex`.
#[repr(C)]
pub struct LeptrisXsltCompileOptions {
    pub struct_size: usize,
    pub base_uri: *const c_char,
    pub resolve_schema: LeptrisSchemaResolver,
    pub schema_user_data: *mut c_void,
    pub flags: c_uint,
}
/// Compile flag: bit0 = XSD 1.1 dialect for imported schemas.
pub const LEPTRIS_XSLT_COMPILE_XSD11: c_uint = 0x1;

pub type LeptrisXsltFnArgKind = c_int;
pub const LEPTRIS_XSLT_FN_ARG_STRING: c_int = 0;
pub const LEPTRIS_XSLT_FN_ARG_NUMBER: c_int = 1;
pub const LEPTRIS_XSLT_FN_ARG_BOOLEAN: c_int = 2;
pub const LEPTRIS_XSLT_FN_ARG_NODESET: c_int = 3;
pub const LEPTRIS_XSLT_FN_ARG_SEQUENCE: c_int = 4;
pub const LEPTRIS_XSLT_FN_ARG_OTHER: c_int = 5;

pub type LeptrisXsltFnCallback =
    Option<unsafe extern "C" fn(call: LeptrisXsltFnCall, user_data: *mut c_void) -> c_int>;
pub type LeptrisXsltFnFreeUserData = Option<unsafe extern "C" fn(user_data: *mut c_void)>;
pub type LeptrisXsltFnInitState =
    Option<unsafe extern "C" fn(user_data: *mut c_void) -> *mut c_void>;
pub type LeptrisXsltFnFreeState =
    Option<unsafe extern "C" fn(state: *mut c_void, user_data: *mut c_void)>;

/// Optional ownership/state hooks for `leptris_xslt_register_function_ex`.
#[repr(C)]
pub struct LeptrisXsltFnHooks {
    pub struct_size: usize,
    pub free_user_data: LeptrisXsltFnFreeUserData,
    pub init_state: LeptrisXsltFnInitState,
    pub free_state: LeptrisXsltFnFreeState,
    pub flags: c_uint,
}

/* Streaming XSLT 3.0 (leptris.h, engine #2684): the grounded-expression
 * static check and the streamed event walker with a chunked output
 * sink. */

/// Streaming output sink callback: called with consecutive chunks of the
/// serialized result. Returns the number of bytes consumed; a short
/// return aborts the transform with `LEPTRIS_ERROR_IO`.
pub type LeptrisXsltSinkWrite =
    Option<unsafe extern "C" fn(user_data: *mut c_void, data: *const c_char, len: usize) -> usize>;

/// Mirror of `LeptrisXsltOutputStream` (leptris.h): `write` is required,
/// `user_data` is passed through unchanged.
#[repr(C)]
pub struct LeptrisXsltOutputStream {
    pub write: LeptrisXsltSinkWrite,
    pub user_data: *mut c_void,
}

/// Mirror of `LeptrisXsltStreamOptions` (leptris.h): append-only ABI —
/// pass `struct_size = size_of::<LeptrisXsltStreamOptions>()`.
#[repr(C)]
pub struct LeptrisXsltStreamOptions {
    pub struct_size: usize,
    pub flags: c_uint,
    pub output_chunk: usize,
    pub capture_limit: usize,
}

/// `LeptrisXsltStreamOptions.flags` bit0: fail with XTSE3430 unless some
/// `xsl:mode` declares `streamable="yes"`.
pub const LEPTRIS_XSLT_STREAM_REQUIRE_STREAMABLE: c_uint = 0x1;

// The C ABI shape is pinned here: the sink is two pointer-sized fields,
// and the options struct is size_t + unsigned (+ pad) + size_t + size_t.
const _: () = {
    assert!(std::mem::size_of::<LeptrisXsltOutputStream>() == 2 * std::mem::size_of::<usize>());
    assert!(std::mem::align_of::<LeptrisXsltOutputStream>() == std::mem::align_of::<usize>());
    assert!(std::mem::size_of::<LeptrisXsltStreamOptions>() == 4 * std::mem::size_of::<usize>());
    assert!(std::mem::align_of::<LeptrisXsltStreamOptions>() == std::mem::align_of::<usize>());
};
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(std::mem::offset_of!(LeptrisXsltStreamOptions, flags) == 8);
    assert!(std::mem::offset_of!(LeptrisXsltStreamOptions, output_chunk) == 16);
    assert!(std::mem::offset_of!(LeptrisXsltStreamOptions, capture_limit) == 24);
};
#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(std::mem::offset_of!(LeptrisXsltStreamOptions, flags) == 4);
    assert!(std::mem::offset_of!(LeptrisXsltStreamOptions, output_chunk) == 8);
    assert!(std::mem::offset_of!(LeptrisXsltStreamOptions, capture_limit) == 12);
};

extern "C" {
    pub fn leptris_xslt_check_streamable(
        xslt: *mut LeptrisXslt,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xslt_apply_stream(
        xslt: *mut LeptrisXslt,
        xml: *const c_char,
        len: usize,
        out: *const LeptrisXsltOutputStream,
        opts: *const LeptrisXsltStreamOptions,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xslt_apply_stream_file(
        xslt: *mut LeptrisXslt,
        path: *const c_char,
        out: *const LeptrisXsltOutputStream,
        opts: *const LeptrisXsltStreamOptions,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
}

/* Diff op kinds and flags (leptris/types.h LeptrisDiffOpType /
 * LeptrisDiffFlags; both enums are int-sized in the C ABI). */
pub const LEPTRIS_DIFF_DEFAULT: c_int = 0;
pub const LEPTRIS_DIFF_IGNORE_WS_TEXT: c_int = 1;
pub const LEPTRIS_DIFF_INSERT: c_int = 1;
pub const LEPTRIS_DIFF_DELETE: c_int = 2;
pub const LEPTRIS_DIFF_UPDATE_TEXT: c_int = 3;
pub const LEPTRIS_DIFF_UPDATE_ATTR: c_int = 4;

/* One XSD validation finding (leptris.h LeptrisXsdErrorRecord,
 * leptris#1841). All strings are schema-owned. */
#[repr(C)]
pub struct LeptrisXsdErrorRecord {
    pub kind: *const c_char,
    pub component: *const c_char,
    pub line: c_uint,
    pub column: c_uint,
    pub message: *const c_char,
}

extern "C" {
    /* XSD validation report + version + file compile */
    pub fn leptris_xsd_compile_file(
        path: *const c_char,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisXsdSchema;
    pub fn leptris_xsd_declaration_count(schema: *mut LeptrisXsdSchema) -> usize;
    pub fn leptris_xsd_version(schema: *mut LeptrisXsdSchema) -> *const c_char;
    pub fn leptris_xsd_error_report(
        schema: *mut LeptrisXsdSchema,
        out: *mut *const LeptrisXsdErrorRecord,
    ) -> usize;

    /* Schematron (leptris.h) */
    pub fn leptris_schematron_parse(
        schema: *const c_char,
        len: usize,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisSchematron;
    pub fn leptris_schematron_parse_file(
        path: *const c_char,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisSchematron;
    pub fn leptris_schematron_parse_phase(
        schema: *const c_char,
        len: usize,
        phase_id: *const c_char,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisSchematron;
    pub fn leptris_schematron_free(sch: *mut LeptrisSchematron);
    pub fn leptris_schematron_valid(
        sch: *mut LeptrisSchematron,
        doc: *mut LeptrisDocument,
    ) -> c_int;
    pub fn leptris_schematron_validate(
        sch: *mut LeptrisSchematron,
        doc: *mut LeptrisDocument,
    ) -> *mut LeptrisDocument;
    pub fn leptris_schematron_error(sch: *mut LeptrisSchematron) -> *const c_char;

    /* XSLT 1.0-3.0 (leptris.h) */
    pub fn leptris_xslt_parse(stylesheet_xml: *const c_char, len: usize) -> *mut LeptrisXslt;
    pub fn leptris_xslt_parse_file(path: *const c_char) -> *mut LeptrisXslt;
    pub fn leptris_xslt_free(xslt: *mut LeptrisXslt);
    pub fn leptris_xslt_apply(
        xslt: *mut LeptrisXslt,
        doc: *mut LeptrisDocument,
    ) -> *mut LeptrisDocument;
    pub fn leptris_xslt_apply_string(
        xslt: *mut LeptrisXslt,
        doc: *mut LeptrisDocument,
    ) -> *mut c_char;
    pub fn leptris_xslt_apply_params(
        xslt: *mut LeptrisXslt,
        doc: *mut LeptrisDocument,
        pairs: *const *const c_char,
        count: usize,
    ) -> *mut LeptrisDocument;
    pub fn leptris_xslt_apply_string_params(
        xslt: *mut LeptrisXslt,
        doc: *mut LeptrisDocument,
        pairs: *const *const c_char,
        count: usize,
    ) -> *mut c_char;
    pub fn leptris_exslt_enable(doc: *mut LeptrisDocument) -> LeptrisStatus;

    /* XSLT 3.0 schema-aware compile options + extension functions
     * (leptris.h, engine v1.10.35) */
    pub fn leptris_alloc_buffer(len: usize) -> *mut c_char;
    pub fn leptris_xslt_parse_ex(
        stylesheet_xml: *const c_char,
        len: usize,
        opts: *const LeptrisXsltCompileOptions,
    ) -> *mut LeptrisXslt;
    pub fn leptris_xslt_parse_file_ex(
        path: *const c_char,
        opts: *const LeptrisXsltCompileOptions,
    ) -> *mut LeptrisXslt;
    pub fn leptris_xslt_is_schema_aware(xslt: *mut LeptrisXslt) -> c_int;
    pub fn leptris_xslt_validate_source(
        xslt: *mut LeptrisXslt,
        doc: *mut LeptrisDocument,
        validation_mode: c_uint,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xslt_register_function(
        xslt: *mut LeptrisXslt,
        ns_uri: *const c_char,
        local_name: *const c_char,
        min_args: c_int,
        max_args: c_int,
        callback: LeptrisXsltFnCallback,
        user_data: *mut c_void,
    ) -> LeptrisStatus;
    pub fn leptris_xslt_register_function_ex(
        xslt: *mut LeptrisXslt,
        ns_uri: *const c_char,
        local_name: *const c_char,
        min_args: c_int,
        max_args: c_int,
        callback: LeptrisXsltFnCallback,
        user_data: *mut c_void,
        hooks: *const LeptrisXsltFnHooks,
    ) -> LeptrisStatus;
    pub fn leptris_xslt_unregister_function(
        xslt: *mut LeptrisXslt,
        ns_uri: *const c_char,
        local_name: *const c_char,
    ) -> LeptrisStatus;
    pub fn leptris_xslt_fn_arg_count(call: LeptrisXsltFnCall) -> usize;
    pub fn leptris_xslt_fn_arg_kind(call: LeptrisXsltFnCall, index: usize)
        -> LeptrisXsltFnArgKind;
    pub fn leptris_xslt_fn_arg_string(call: LeptrisXsltFnCall, index: usize) -> *const c_char;
    pub fn leptris_xslt_fn_arg_number(
        call: LeptrisXsltFnCall,
        index: usize,
        out: *mut f64,
    ) -> c_int;
    pub fn leptris_xslt_fn_arg_boolean(
        call: LeptrisXsltFnCall,
        index: usize,
        out: *mut c_int,
    ) -> c_int;
    pub fn leptris_xslt_fn_arg_type_name(
        call: LeptrisXsltFnCall,
        index: usize,
    ) -> *const c_char;
    pub fn leptris_xslt_fn_arg_node_count(call: LeptrisXsltFnCall, index: usize) -> usize;
    pub fn leptris_xslt_fn_arg_node(
        call: LeptrisXsltFnCall,
        index: usize,
        node_index: usize,
    ) -> LeptrisNodeRef;
    pub fn leptris_xslt_fn_arg_item_count(call: LeptrisXsltFnCall, index: usize) -> usize;
    pub fn leptris_xslt_fn_arg_item_string(
        call: LeptrisXsltFnCall,
        index: usize,
        item_index: usize,
    ) -> *const c_char;
    pub fn leptris_xslt_fn_context_node(call: LeptrisXsltFnCall) -> LeptrisNodeRef;
    pub fn leptris_xslt_fn_current_node(call: LeptrisXsltFnCall) -> LeptrisNodeRef;
    pub fn leptris_xslt_fn_context_position(call: LeptrisXsltFnCall) -> f64;
    pub fn leptris_xslt_fn_context_size(call: LeptrisXsltFnCall) -> f64;
    pub fn leptris_xslt_fn_namespace_uri(
        call: LeptrisXsltFnCall,
        prefix: *const c_char,
    ) -> *const c_char;
    pub fn leptris_xslt_fn_user_data(call: LeptrisXsltFnCall) -> *mut c_void;
    pub fn leptris_xslt_fn_state(call: LeptrisXsltFnCall) -> *mut c_void;
    pub fn leptris_xslt_fn_fail(
        call: LeptrisXsltFnCall,
        code: *const c_char,
        message: *const c_char,
    );
    pub fn leptris_xslt_fn_return_string(call: LeptrisXsltFnCall, value: *const c_char);
    pub fn leptris_xslt_fn_return_number(call: LeptrisXsltFnCall, value: f64);
    pub fn leptris_xslt_fn_return_boolean(call: LeptrisXsltFnCall, value: c_int);
    pub fn leptris_xslt_fn_return_nodes(
        call: LeptrisXsltFnCall,
        nodes: *const LeptrisNodeRef,
        count: usize,
    );

    /* XQuery 1.0 (leptris/xquery/xquery.h) */
    pub fn leptris_xquery_parse(query: *const c_char, len: usize) -> *mut LeptrisXQuery;
    pub fn leptris_xquery_eval(
        query: *mut LeptrisXQuery,
        doc: *mut LeptrisDocument,
        context_node: *mut LeptrisElement,
    ) -> *mut LeptrisXPathResult;
    pub fn leptris_xquery_eval_params(
        query: *mut LeptrisXQuery,
        doc: *mut LeptrisDocument,
        context_node: *mut LeptrisElement,
        names: *const *const c_char,
        selects: *const *const c_char,
        count: usize,
    ) -> *mut LeptrisXPathResult;
    pub fn leptris_xquery_free(query: *mut LeptrisXQuery);

    /* XML diff (leptris.h) */
    pub fn leptris_diff(
        a: *mut LeptrisDocument,
        b: *mut LeptrisDocument,
        flags: c_int,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisDiff;
    pub fn leptris_diff_free(diff: *mut LeptrisDiff);
    pub fn leptris_diff_op_count(diff: *mut LeptrisDiff) -> usize;
    pub fn leptris_diff_op_type(diff: *mut LeptrisDiff, index: usize) -> c_int;
    pub fn leptris_diff_op_path(diff: *mut LeptrisDiff, index: usize) -> *const c_char;
    pub fn leptris_diff_op_name(diff: *mut LeptrisDiff, index: usize) -> *const c_char;
    pub fn leptris_diff_op_before(diff: *mut LeptrisDiff, index: usize) -> *const c_char;
    pub fn leptris_diff_op_after(diff: *mut LeptrisDiff, index: usize) -> *const c_char;
    pub fn leptris_diff_serialize(diff: *mut LeptrisDiff) -> *mut c_char;

    /* Descriptor plan (leptris/descriptor.h) */
    pub fn leptris_plan_abi_version() -> u32;
    pub fn leptris_plan_spec_struct_size() -> usize;
    pub fn leptris_plan_element_row_size() -> usize;
    pub fn leptris_plan_child_row_size() -> usize;
    pub fn leptris_plan_attr_row_size() -> usize;
    pub fn leptris_plan_predicate_row_size() -> usize;
    pub fn leptris_plan_build(
        spec: *const LeptrisPlanSpec,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisPlan;
    pub fn leptris_plan_free(plan: *mut LeptrisPlan);
    pub fn leptris_plan_walk(
        doc: *mut LeptrisDocument,
        ctx: *mut LeptrisElement,
        plan: *mut LeptrisPlan,
        status: *mut LeptrisStatus,
    ) -> *mut LeptrisPlanResult;
    pub fn leptris_plan_result_free(result: *mut LeptrisPlanResult);
    pub fn leptris_plan_value_kind(v: *mut LeptrisPlanResult) -> c_int;
    pub fn leptris_plan_value_name(v: *mut LeptrisPlanResult) -> *const c_char;
    pub fn leptris_plan_value_type_tag(v: *mut LeptrisPlanResult) -> u8;
    pub fn leptris_plan_value_string(v: *mut LeptrisPlanResult) -> *const c_char;
    pub fn leptris_plan_value_length(v: *mut LeptrisPlanResult) -> usize;
    pub fn leptris_plan_value_position(v: *mut LeptrisPlanResult) -> usize;
    pub fn leptris_plan_value_node_kind(v: *mut LeptrisPlanResult) -> u8;
    pub fn leptris_plan_value_order_index(v: *mut LeptrisPlanResult) -> u32;
    pub fn leptris_plan_value_count(v: *mut LeptrisPlanResult) -> usize;
    pub fn leptris_plan_value_at(v: *mut LeptrisPlanResult, i: usize) -> *mut LeptrisPlanResult;
    pub fn leptris_plan_value_attribute(
        v: *mut LeptrisPlanResult,
        wire_name: *const c_char,
    ) -> *const c_char;
}

/* Plan kind / flag / ns-form / value-kind constants
 * (leptris/descriptor.h). Enum values only ever append. */
pub const LEPTRIS_PLAN_ABI_VERSION: u32 = 1;
pub const LEPTRIS_PLAN_KIND_SCALAR: u8 = 1;
pub const LEPTRIS_PLAN_KIND_COLLECTION: u8 = 2;
pub const LEPTRIS_PLAN_KIND_NESTED: u8 = 3;
pub const LEPTRIS_PLAN_KIND_RAW: u8 = 4;
pub const LEPTRIS_PLAN_KIND_CONTENT: u8 = 5;
pub const LEPTRIS_PLAN_KIND_CALLBACK: u8 = 6;
pub const LEPTRIS_PLAN_KIND_WILDCARD: u8 = 7;

pub const LEPTRIS_PLAN_FLAG_MIXED_CONTENT: u16 = 0x1;
pub const LEPTRIS_PLAN_FLAG_ORDERED: u16 = 0x2;
pub const LEPTRIS_PLAN_FLAG_CDATA: u16 = 0x4;
pub const LEPTRIS_PLAN_FLAG_NS_LENIENT: u16 = 0x8;
pub const LEPTRIS_PLAN_FLAG_EMIT_ORDER_SPINE: u16 = 0x10;

pub const LEPTRIS_PLAN_NS_NONE: u8 = 0;
pub const LEPTRIS_PLAN_NS_EXACT: u8 = 1;
pub const LEPTRIS_PLAN_NS_ANY: u8 = 2;
pub const LEPTRIS_PLAN_NS_UNQUALIFIED: u8 = 3;

pub const LEPTRIS_PLAN_VALUE_ELEMENT: c_int = 0;
pub const LEPTRIS_PLAN_VALUE_SCALAR: c_int = 1;
pub const LEPTRIS_PLAN_VALUE_COLLECTION: c_int = 2;
pub const LEPTRIS_PLAN_VALUE_RAW: c_int = 3;
pub const LEPTRIS_PLAN_VALUE_CALLBACK: c_int = 4;

/* `leptris/descriptor.h` POD records. Field order is the ABI — the
 * layout gate in `plan::tests` compares every size against the
 * loaded engine's own `leptris_plan_*_row_size` introspection. */
#[repr(C)]
pub struct LeptrisAttrPredicate {
    pub wire_name: *const c_char,
    pub expected_value: *const c_char,
}

#[repr(C)]
pub struct LeptrisAttrPlan {
    pub wire_name: *const c_char,
    pub kind: u8,
    pub type_tag: u8,
    pub predicate_count: u16,
    pub pad_pred: u16,
    pub predicates: *const LeptrisAttrPredicate,
    pub ns_form: u8,
    pub pad_ns: u8,
    pub ns_uri: *const c_char,
    pub ns_prefix: *const c_char,
}

#[repr(C)]
pub struct LeptrisChildPlan {
    pub wire_name: *const c_char,
    pub kind: u8,
    pub type_tag: u8,
    pub child_plan_index: i32,
    pub ns_form: u8,
    pub pad0: u8,
    pub ns_uri: *const c_char,
    pub predicate_count: u16,
    pub pad_pred: u16,
    pub predicates: *const LeptrisAttrPredicate,
    pub ns_prefix: *const c_char,
}

#[repr(C)]
pub struct LeptrisElementPlan {
    pub element_name: *const c_char,
    pub ns_form: u8,
    pub pad0: u8,
    pub ns_uri: *const c_char,
    pub attribute_count: u32,
    pub child_count: u32,
    pub attribute_plans: *const LeptrisAttrPlan,
    pub child_plans: *const LeptrisChildPlan,
    pub flags: u16,
    pub pad1: u16,
    pub ns_prefix: *const c_char,
}

#[repr(C)]
pub struct LeptrisPlanSpec {
    pub abi_version: u32,
    pub plan_count: u32,
    pub plans: *const LeptrisElementPlan,
}

/* ---- Streaming XML writer (leptris-rs#215) — the streaming-sink
 * face in `include/leptris/dom/serialize.h`. Engine v1.10.38+. ---- */
#[repr(C)]
pub struct LeptrisXmlWriter {
    _private: [u8; 0],
}

/// Sink callback: returns the number of bytes consumed; a short return
/// aborts the writer with LEPTRIS_ERROR_IO.
pub type LeptrisXmlWriterSinkWrite = Option<
    unsafe extern "C" fn(user_data: *mut c_void, data: *const c_char, len: usize) -> usize,
>;

/// `LeptrisXmlWriterOptions` (leptris/dom/serialize.h) — trailing-additive
/// ABI: `struct_size` must equal `leptris_xml_writer_options_struct_size()`.
#[repr(C)]
pub struct LeptrisXmlWriterOptions {
    pub struct_size: usize,
    pub indent: c_int,
    pub xml_declaration: c_int,
    pub encoding: *const c_char,
    pub xml_version: *const c_char,
    pub standalone: c_int,
    pub indent_unit: *const c_char,
    pub expand_empty: c_int,
    pub line_ending: *const c_char,
    pub bom: c_int,
    pub write: LeptrisXmlWriterSinkWrite,
    pub user_data: *mut c_void,
}

pub const LEPTRIS_XML_WRITER_MIXED: c_uint = 1;

extern "C" {
    pub fn leptris_xml_writer_options_struct_size() -> usize;
    pub fn leptris_xml_writer_new(
        options: *const LeptrisXmlWriterOptions,
        out: *mut *mut LeptrisXmlWriter,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_free(writer: *mut LeptrisXmlWriter);
    pub fn leptris_xml_writer_start_document(
        writer: *mut LeptrisXmlWriter,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_declaration(
        writer: *mut LeptrisXmlWriter,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_doctype(
        writer: *mut LeptrisXmlWriter,
        name: *const c_char,
        public_id: *const c_char,
        system_id: *const c_char,
        internal_subset: *const c_char,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_start_element(
        writer: *mut LeptrisXmlWriter,
        prefix: *const c_char,
        local: *const c_char,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_start_element_flags(
        writer: *mut LeptrisXmlWriter,
        prefix: *const c_char,
        local: *const c_char,
        flags: c_uint,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_empty_element(
        writer: *mut LeptrisXmlWriter,
        prefix: *const c_char,
        local: *const c_char,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_end_element(
        writer: *mut LeptrisXmlWriter,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_ns_decl(
        writer: *mut LeptrisXmlWriter,
        prefix: *const c_char,
        uri: *const c_char,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_attribute(
        writer: *mut LeptrisXmlWriter,
        name: *const c_char,
        value: *const c_char,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_text(
        writer: *mut LeptrisXmlWriter,
        text: *const c_char,
        len: usize,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_cdata(
        writer: *mut LeptrisXmlWriter,
        data: *const c_char,
        len: usize,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_comment(
        writer: *mut LeptrisXmlWriter,
        data: *const c_char,
        len: usize,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_pi(
        writer: *mut LeptrisXmlWriter,
        target: *const c_char,
        data: *const c_char,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_raw(
        writer: *mut LeptrisXmlWriter,
        data: *const c_char,
        len: usize,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
    pub fn leptris_xml_writer_flush(
        writer: *mut LeptrisXmlWriter,
        errbuf: *mut c_char,
        errcap: usize,
    ) -> LeptrisStatus;
}
