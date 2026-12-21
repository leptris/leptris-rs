//! Serialization options (#113): the safe wrapper over the engine's
//! `LeptrisSerializeExtOptions` — `html_method` (§16.2, #1309) and
//! `indent_html` (#1635).
//!
//! Expected byte shapes mirror the engine's own serializer suite
//! (`test/serializer/test_serialize.cpp` `SerializeOptions.IndentHtml*`).

use leptris::{
    serialize_html, serialize_html_with_options, serialize_with, serialize_with_options, Document,
    HtmlMethod, SerializeOptions,
};

#[test]
fn html_method_and_indent_html_nest_block_children() {
    // Engine pin: SerializeOptions.IndentHtmlNestsBlockChildren.
    let xml = b"<html><head><title>T</title></head><body>\
                <div id=\"a\"><p>x</p><span>y</span></div>\
                <script>if (a &lt; b) { c(); }</script></body></html>";
    let doc = Document::parse(xml).unwrap();
    let out = serialize_with(
        &doc,
        &SerializeOptions {
            indent: 2,
            html_method: HtmlMethod::Html,
            indent_html: true,
            ..SerializeOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        out,
        "<html>\n\
         \x20\x20<head><title>T</title></head>\n\
         \x20\x20<body>\n\
         \x20\x20\x20\x20<div id=\"a\">\n\
         \x20\x20\x20\x20\x20\x20<p>x</p>\n\
         \x20\x20\x20\x20\x20\x20<span>y</span>\n\
         \x20\x20\x20\x20</div>\n\
         \x20\x20\x20\x20<script>if (a < b) { c(); }</script>\n\
         \x20\x20</body>\n\
         </html>"
    );
}

#[test]
fn html_method_without_indent_html_stays_newline_only() {
    // Engine pin: SerializeOptions.IndentHtmlLegacyStaysNewlineOnly.
    let doc =
        Document::parse(b"<html><body><div><p>one</p><p>two</p></div></body></html>").unwrap();
    let out = serialize_with(
        &doc,
        &SerializeOptions {
            indent: 2,
            html_method: HtmlMethod::Html,
            indent_html: false,
            ..SerializeOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        out,
        "<html><body><div>\n<p>one</p>\n<p>two</p>\n</div></body></html>"
    );
}

#[test]
fn html_method_xml_forces_xml_on_an_html_document() {
    // WHATWG default serialization breaks lines between list items (the
    // HTML method); forcing the XML method drops the HTML-method layout.
    let doc = Document::parse_html(b"<ul><li>one<li>two</ul>").unwrap();
    assert_eq!(
        doc.serialize().unwrap(),
        "<html><head></head><body><ul><li>one</li>\n<li>two</li></ul></body></html>"
    );
    let xml_method = serialize_with(
        &doc,
        &SerializeOptions {
            html_method: HtmlMethod::Xml,
            ..SerializeOptions::default()
        },
    )
    .unwrap();
    assert!(
        !xml_method.contains("</li>\n<li>"),
        "XML method must not apply the HTML newline layout: {xml_method}"
    );
    assert!(
        xml_method.contains("<li>one</li><li>two</li>"),
        "{xml_method}"
    );
}

#[test]
fn document_default_keeps_html_serialization_for_html_documents() {
    let doc = Document::parse_html(b"<p>hi</p>").unwrap();
    let out = serialize_with(
        &doc,
        &SerializeOptions {
            html_method: HtmlMethod::DocumentDefault,
            ..SerializeOptions::default()
        },
    )
    .unwrap();
    assert_eq!(out, "<html><head></head><body><p>hi</p></body></html>");
}

#[test]
fn serialize_with_options_matches_serialize_with_defaults() {
    let doc = Document::parse(b"<r><a/><b>x</b></r>").unwrap();
    let old = serialize_with_options(&doc, 2, false, true).unwrap();
    let new = serialize_with(
        &doc,
        &SerializeOptions {
            indent: 2,
            xml_declaration: false,
            expand_empty: true,
            ..SerializeOptions::default()
        },
    )
    .unwrap();
    assert_eq!(old, new);
    assert_eq!(new, "<r>\n  <a></a>\n  <b>x</b>\n</r>");
}

// ---- #126: safe HTML-method serialization on any document -----------

/// The engine's C `leptris_document_serialize_html` entrypoint, called
/// directly (declared locally like `tests/descriptor_abi.rs`) for the
/// parity assertions below.
mod c_html_serialize {
    use std::ffi::{c_char, c_int, CStr, CString};

    #[repr(C)]
    pub struct SerializeOptions {
        pub indent: c_int,
        pub xml_declaration: c_int,
        pub encoding: *const c_char,
    }
    #[repr(C)]
    pub struct Doc {
        _private: [u8; 0],
    }
    extern "C" {
        fn leptris_parse_string(xml: *const c_char, len: usize, status: *mut c_int) -> *mut Doc;
        fn leptris_document_free(doc: *mut Doc);
        fn leptris_document_serialize_html(
            doc: *mut Doc,
            options: *const SerializeOptions,
        ) -> *mut c_char;
        fn leptris_free_string(s: *mut c_char);
    }

    pub fn serialize_html(doc_xml: &[u8], indent: i32, xml_declaration: bool) -> String {
        let mut status: c_int = 0;
        unsafe {
            let doc = leptris_parse_string(
                doc_xml.as_ptr() as *const c_char,
                doc_xml.len(),
                &mut status,
            );
            assert!(!doc.is_null(), "C parse failed (status {status})");
            let encoding = CString::new("UTF-8").unwrap();
            let opts = SerializeOptions {
                indent,
                xml_declaration: xml_declaration as c_int,
                encoding: encoding.as_ptr(),
            };
            let raw = leptris_document_serialize_html(doc, &opts);
            assert!(!raw.is_null(), "C serialize_html failed");
            let out = CStr::from_ptr(raw).to_string_lossy().into_owned();
            leptris_free_string(raw);
            leptris_document_free(doc);
            out
        }
    }
}

#[test]
fn serialize_html_forces_the_html_method_on_an_xml_document() {
    // The safe API works on ANY document (parsed as XML, not HTML):
    // void elements unclosed, no XML declaration.
    let doc = Document::parse(b"<html><body><br/><p>x</p></body></html>").unwrap();
    let out = serialize_html(&doc, 0, false, false).unwrap();
    assert!(
        out.contains("<br>"),
        "void element must stay unclosed: {out}"
    );
    assert!(!out.contains("<?xml"), "{out}");
    assert_eq!(doc.serialize_html().unwrap(), out);
}

#[test]
fn serialize_html_matches_c_entrypoint() {
    let inputs: &[&[u8]] = &[
        b"<html><body><br/><img src=\"x\"/><p>a &amp; b</p></body></html>",
        b"<r><empty/><t>text</t></r>",
        b"<div class=\"c\"><span>x</span><hr/></div>",
    ];
    for input in inputs {
        for (indent, decl) in [(0, false), (2, false), (0, true)] {
            let doc = Document::parse(input).unwrap();
            let ours = serialize_html(&doc, indent, decl, false).unwrap();
            let theirs = c_html_serialize::serialize_html(input, indent, decl);
            assert_eq!(
                ours,
                theirs,
                "input {:?} indent {indent} decl {decl}",
                String::from_utf8_lossy(input)
            );
        }
    }
}

#[test]
fn serialize_html_with_options_honors_indent_html_and_forces_html_method() {
    let doc =
        Document::parse(b"<html><body><div><p>x</p><span>y</span></div></body></html>").unwrap();
    let out = serialize_html_with_options(
        &doc,
        &SerializeOptions {
            indent: 2,
            indent_html: true,
            ..SerializeOptions::default()
        },
    )
    .unwrap();
    assert!(out.contains("\n  <body>"), "{out}");
    // html_method is forced to Html even when the caller passes Xml.
    let forced = serialize_html_with_options(
        &doc,
        &SerializeOptions {
            html_method: HtmlMethod::Xml,
            ..SerializeOptions::default()
        },
    )
    .unwrap();
    assert_eq!(forced, doc.serialize_html().unwrap());
}
