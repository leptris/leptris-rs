//! The HTML faces (#91): `Document::parse_html` — the WHATWG-conformant
//! engine — and `Document::parse_html4` — the libxml2/Nokogiri
//! compatibility engine.
//!
//! Every expected byte below is the engine's own suite pin: the same
//! inputs and shapes `test/html/test_html.cpp` asserts (the C ground
//! truth the ruby/JS bindings are measured against).

use leptris::Document;

#[test]
fn whatwg_synthesizes_the_full_document_shape() {
    // The WHATWG engine always carries a (possibly empty) <head>.
    let doc = Document::parse_html(b"<p>hi</p>").unwrap();
    assert_eq!(
        doc.serialize().unwrap(),
        "<html><head></head><body><p>hi</p></body></html>"
    );
}

#[test]
fn html4_synthesizes_the_nokogiri_shape() {
    // Nokogiri/libxml2 shape: html > body only — no empty head.
    let doc = Document::parse_html4(b"<p>x</p>").unwrap();
    assert_eq!(
        doc.serialize().unwrap(),
        "<html><body><p>x</p></body></html>"
    );
}

#[test]
fn style_and_script_lift_into_head_on_whatwg_stay_in_body_on_html4() {
    // The WHATWG full "in head" set lifts leading script/style; the
    // html4 entry keeps the libxml2 shape (leading script/style in
    // body).
    let w = Document::parse_html(b"<style>s{}</style><p>x</p>").unwrap();
    assert_eq!(
        w.serialize().unwrap(),
        "<html><head><style>s{}</style></head><body><p>x</p></body></html>"
    );
    let h4 = Document::parse_html4(b"<style>s{}</style><p>x</p>").unwrap();
    assert_eq!(
        h4.serialize().unwrap(),
        "<html><body><style>s{}</style><p>x</p></body></html>"
    );

    let w = Document::parse_html(b"<script>1<2</script><p>x</p>").unwrap();
    assert_eq!(
        w.serialize().unwrap(),
        "<html><head><script>1<2</script></head><body><p>x</p></body></html>"
    );
    let h4 = Document::parse_html4(b"<script>1<2</script><p>x</p>").unwrap();
    assert_eq!(
        h4.serialize().unwrap(),
        "<html><body><script>1<2</script><p>x</p></body></html>"
    );
}

#[test]
fn title_lifts_into_head_in_both_engines() {
    let parses = [Document::parse_html, Document::parse_html4];
    for parse in parses {
        let doc = parse(b"<title>T</title><p>x</p>").unwrap();
        assert_eq!(
            doc.serialize().unwrap(),
            "<html><head><title>T</title></head><body><p>x</p></body></html>"
        );
    }
}

#[test]
fn implied_end_tags_close_li() {
    let doc = Document::parse_html(b"<ul><li>one<li>two</ul>").unwrap();
    // The HTML serialization method breaks lines between list items.
    assert_eq!(
        doc.serialize().unwrap(),
        "<html><head></head><body><ul><li>one</li>\n<li>two</li></ul></body></html>"
    );
    // The result queries like any libleptris document.
    assert_eq!(doc.xpath("//li").unwrap().len(), 2);
}

#[test]
fn whatwg_implies_tbody_html4_keeps_rows_bare() {
    let w = Document::parse_html(b"<table><tr><td>a<td>b<tr><td>c</table>").unwrap();
    assert_eq!(
        w.serialize().unwrap(),
        "<html><head></head><body><table><tbody><tr><td>a</td>\n<td>b</td></tr>\
         <tr><td>c</td></tr></tbody></table></body></html>"
    );

    let h4 = Document::parse_html4(b"<table><tr><td>a<td>b<tr><td>c</table>").unwrap();
    assert_eq!(
        h4.serialize().unwrap(),
        "<html><body><table><tr><td>a</td>\n<td>b</td></tr>\
         <tr><td>c</td></tr></table></body></html>"
    );
}

#[test]
fn void_elements_serialize_with_the_html_method() {
    // HTML-parsed documents default to the HTML serialization
    // method (engine #1309): <br>, not <br/>.
    let doc = Document::parse_html(b"<br><p>hi</p>").unwrap();
    assert_eq!(
        doc.serialize().unwrap(),
        "<html><head></head><body><br><p>hi</p></body></html>"
    );
}

#[test]
fn tag_and_attribute_names_are_lowercased() {
    let doc = Document::parse_html(b"<DIV CLASS='Big'>x</DIV>").unwrap();
    let hits = doc.xpath("//div").unwrap();
    assert_eq!(hits.len(), 1);
    let div = hits.element(0).unwrap();
    assert_eq!(div.name(), "div");
    assert_eq!(div.attribute("class"), Some("Big"));
}

#[test]
fn named_and_numeric_entities_decode() {
    let doc = Document::parse_html(b"<p title='a &amp; b'>x &nbsp;&copy; &#65;</p>").unwrap();
    let p = doc.xpath("//p").unwrap().element(0).unwrap();
    assert_eq!(p.attribute("title"), Some("a & b"));
    assert_eq!(p.text(), Some("x \u{00a0}\u{00a9} A"));
}

#[test]
fn script_and_style_bodies_are_raw_text() {
    // < and > inside raw-text elements stay verbatim.
    let doc = Document::parse_html(b"<script>if (a < b) { x(); }</script>").unwrap();
    assert_eq!(
        doc.xpath("string(//script)").unwrap().to_string(),
        "if (a < b) { x(); }"
    );
}

#[test]
fn head_body_and_attributes_are_reachable_through_the_tree_api() {
    let doc = Document::parse_html(b"<title>T</title><p>hi</p>").unwrap();
    let root = doc.root().unwrap();
    assert_eq!(root.name(), "html");
    assert_eq!(
        root.child("head").unwrap().child("title").unwrap().text(),
        Some("T")
    );
    let body = root.child("body").unwrap();
    assert_eq!(body.child("p").unwrap().text(), Some("hi"));

    // Minimized (boolean) attributes store the empty string.
    let doc = Document::parse_html(b"<a href=/x hidden>y</a>").unwrap();
    let a = doc.xpath("//a").unwrap().element(0).unwrap();
    let attrs: Vec<_> = a
        .attributes()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert_eq!(
        attrs,
        vec![
            ("href".to_string(), "/x".to_string()),
            ("hidden".to_string(), String::new()),
        ]
    );
}

#[test]
fn html_degrades_where_xml_errors() {
    // XML: a malformed document is a hard parse error.
    assert!(Document::parse(b"<unclosed>").is_err());
    // HTML: malformed input never fails the parse — it degrades;
    // only NULL input / OOM return NULL on the C side.
    let doc = Document::parse_html(b"<unclosed>").unwrap();
    assert_eq!(
        doc.serialize().unwrap(),
        "<html><head></head><body><unclosed></unclosed></body></html>"
    );
}

#[test]
fn empty_input_is_still_a_document() {
    // "Nothing parsed" is not an error in lenient HTML mode
    // (engine suite: EmptyShapeInputsAreDocuments).
    let w = Document::parse_html(b"").unwrap();
    assert_eq!(w.root().unwrap().name(), "html");
    let h4 = Document::parse_html4(b"").unwrap();
    assert_eq!(h4.root().unwrap().name(), "html");
}

#[test]
fn html_documents_free_cleanly() {
    // Drop path: many documents, no leaks (CI runs ASAN).
    for _ in 0..100 {
        let doc = Document::parse_html(b"<ul><li>a<li>b</ul>").unwrap();
        let _ = doc.xpath("//li").unwrap().len();
        let _ = doc.serialize().unwrap();
    }
}
