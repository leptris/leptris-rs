use leptris::{c14n_canonicalize, C14NVersion, Document};

#[test]
fn document_level_pis_are_newline_framed() {
    let doc =
        Document::parse(b"<?pi before?><root><?pi inner?></root><?pi after?>").expect("parses");
    let canonical = c14n_canonicalize(&doc, C14NVersion::V11).expect("c14n");
    assert_eq!(
        canonical,
        "<?pi before?>\n<root><?pi inner?></root>\n<?pi after?>"
    );
}

#[test]
fn pi_data_whitespace_is_preserved() {
    let doc = Document::parse(br#"<root><?xml-stylesheet href="a.css" type="text/css"?>x</root>"#)
        .expect("parses");
    let canonical = c14n_canonicalize(&doc, C14NVersion::V11).expect("c14n");
    assert_eq!(
        canonical,
        r#"<root><?xml-stylesheet href="a.css" type="text/css"?>x</root>"#
    );
}
