//! Serialization options (#113): the safe wrapper over the engine's
//! `LeptrisSerializeExtOptions` — `html_method` (§16.2, #1309) and
//! `indent_html` (#1635).
//!
//! Expected byte shapes mirror the engine's own serializer suite
//! (`test/serializer/test_serialize.cpp` `SerializeOptions.IndentHtml*`).

use leptris::{serialize_with, serialize_with_options, Document, HtmlMethod, SerializeOptions};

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
