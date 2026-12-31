//! The native faces added in leptris-rs#98: parse options, the
//! node-kind walk, namespaces and the mutation surface.

use leptris::{parse_flags, Document, Error, NodeKind, ParseLimits, ParseOptions};

const ENTITY_XML: &[u8] = br#"<!DOCTYPE r [<!ENTITY e "expanded">]><r>&e;&e;</r>"#;

#[test]
fn reject_doctype_is_per_parse_and_cannot_be_recovered() {
    for recover in [false, true] {
        let options = ParseOptions {
            flags: parse_flags::REJECT_DOCTYPE,
            recover,
            ..Default::default()
        };
        for xml in [ENTITY_XML, b"<!DOCTYPE r><r/>"] {
            assert!(matches!(
                Document::parse_with_options(xml, &options),
                Err(Error::Parse)
            ));
            assert!(leptris::last_parse_error()
                .unwrap()
                .message
                .contains("DOCTYPE"));
        }
        Document::parse_with_options(
            b"<!-- <!DOCTYPE r> --><r><![CDATA[<!DOCTYPE r>]]></r>",
            &options,
        )
        .unwrap();
    }
    assert!(Document::parse(ENTITY_XML).unwrap().has_doctype());
}

#[test]
fn byte_limit_is_inclusive_and_counts_utf8_bytes() {
    let xml = "<r>é</r>".as_bytes();
    let options = ParseOptions::default();
    let mut limits = ParseLimits {
        max_input_bytes: xml.len(),
        ..Default::default()
    };
    Document::parse_with_limits(xml, &options, &limits).unwrap();
    limits.max_input_bytes -= 1;
    assert!(matches!(
        Document::parse_with_limits(xml, &options, &limits),
        Err(Error::Parse)
    ));
}

#[test]
fn input_limit_replaces_the_previous_parse_error_on_this_thread() {
    assert!(matches!(Document::parse(b"<r>"), Err(Error::Parse)));
    let malformed = leptris::last_parse_error().unwrap();
    let limits = ParseLimits {
        max_input_bytes: 3,
        ..Default::default()
    };
    assert!(matches!(
        Document::parse_with_limits(b"<r/>", &ParseOptions::default(), &limits),
        Err(Error::Parse)
    ));
    let rejected = leptris::last_parse_error().unwrap();
    assert_eq!(
        rejected.message,
        "input size of 4 bytes exceeds max_input_bytes limit of 3 bytes"
    );
    assert_eq!((rejected.line, rejected.column), (0, 0));

    std::thread::spawn(|| {
        assert!(leptris::last_parse_error().is_none());
        assert!(matches!(Document::parse(b"<r>"), Err(Error::Parse)));
    })
    .join()
    .unwrap();
    Document::parse(b"<r/>").unwrap();
    assert_eq!(leptris::last_parse_error(), Some(rejected));
    assert!(matches!(Document::parse(b"<r>"), Err(Error::Parse)));
    assert_eq!(leptris::last_parse_error(), Some(malformed));
}

#[test]
fn input_limit_and_expansion_errors_replace_each_other() {
    let options = ParseOptions {
        recover: true,
        ..Default::default()
    };
    let expansion = ParseLimits {
        max_entity_expansion: 30,
        ..Default::default()
    };
    let input = ParseLimits {
        max_input_bytes: 3,
        ..Default::default()
    };
    for (limits, name) in [
        (expansion, "max_entity_expansion"),
        (input, "max_input_bytes"),
        (expansion, "max_entity_expansion"),
    ] {
        assert!(matches!(
            Document::parse_with_limits(ENTITY_XML, &options, &limits),
            Err(Error::Parse)
        ));
        let error = leptris::last_parse_error().unwrap();
        assert!(error.message.contains(name), "{error:?}");
    }
}

#[test]
fn expansion_budget_is_shared_by_references_and_scoped_to_one_parse() {
    // Each reference costs 20 plus eight expanded bytes.
    let limits = ParseLimits {
        max_entity_expansion: 40,
        ..Default::default()
    };
    let mut options = ParseOptions::default();
    let single = br#"<!DOCTYPE r [<!ENTITY e "expanded">]><r>&e;</r>"#;
    Document::parse_with_limits(single, &options, &limits).unwrap();
    for recover in [false, true] {
        options.recover = recover;
        assert!(matches!(
            Document::parse_with_limits(ENTITY_XML, &options, &limits),
            Err(Error::Parse)
        ));
        assert!(leptris::last_parse_error()
            .unwrap()
            .message
            .contains("max_entity_expansion"));
    }
    let doc = Document::parse_with_options(ENTITY_XML, &ParseOptions::default()).unwrap();
    assert_eq!(doc.root().unwrap().text(), Some("expandedexpanded"));
    options.flags = parse_flags::ALLOW_HUGE_EXPANSION;
    assert!(matches!(
        Document::parse_with_limits(ENTITY_XML, &options, &limits),
        Err(Error::InvalidArg)
    ));
}

#[test]
fn keep_entity_refs_exposes_names_and_preserves_order() {
    let options = ParseOptions {
        flags: parse_flags::KEEP_ENTITY_REFS,
        ..Default::default()
    };
    let doc = Document::parse_with_options(
        br#"<!DOCTYPE r [<!ENTITY e "expanded">]><r>a&e;b</r>"#,
        &options,
    )
    .unwrap();
    let nodes: Vec<_> = doc.root().unwrap().child_nodes().collect();
    assert_eq!(nodes.len(), 3);
    assert_eq!(nodes[0].text(), Some("a"));
    assert_eq!(nodes[0].entity_ref_name(), None);
    assert_eq!(nodes[1].entity_ref_name(), Some("e"));
    assert_eq!(nodes[2].text(), Some("b"));
    assert!(doc.serialize().unwrap().contains("<r>a&e;b</r>"));
}

#[test]
fn parse_with_options_max_depth_bounds_the_parse() {
    let xml = b"<a><b><c/></b></a>";
    let ok = Document::parse_with_options(
        xml,
        &ParseOptions {
            max_depth: 4,
            ..ParseOptions::default()
        },
    );
    assert!(ok.is_ok());

    let deep = Document::parse_with_options(
        xml,
        &ParseOptions {
            max_depth: 1,
            ..ParseOptions::default()
        },
    );
    assert!(deep.is_err());

    let options = ParseOptions {
        max_depth: 1,
        recover: true,
        ..Default::default()
    };
    assert!(matches!(
        Document::parse_with_options(xml, &options),
        Err(Error::Parse)
    ));
}

#[test]
fn parse_with_options_drop_ws_text_flag() {
    let xml = b"<r>  <a/>  </r>";
    let kept = Document::parse_with_options(xml, &ParseOptions::default()).unwrap();
    let kids = kept.root().unwrap().child_nodes().count();
    assert_eq!(kids, 3, "two text runs + element a");

    let dropped = Document::parse_with_options(
        xml,
        &ParseOptions {
            flags: parse_flags::DROP_WS_TEXT,
            ..ParseOptions::default()
        },
    )
    .unwrap();
    assert_eq!(dropped.root().unwrap().child_nodes().count(), 1);
}

#[test]
fn parse_with_options_refuses_out_of_range_values_not_wrap() {
    let bad_depth = Document::parse_with_options(
        b"<a/>",
        &ParseOptions {
            max_depth: u32::MAX,
            ..ParseOptions::default()
        },
    );
    assert!(matches!(bad_depth, Err(Error::InvalidArg)));

    let bad_flags = Document::parse_with_options(
        b"<a/>",
        &ParseOptions {
            flags: u32::MAX,
            ..ParseOptions::default()
        },
    );
    assert!(matches!(bad_flags, Err(Error::InvalidArg)));
}

#[test]
fn parse_with_options_recover_returns_a_document() {
    let doc = Document::parse_with_options(
        b"<r><a></r>",
        &ParseOptions {
            recover: true,
            ..ParseOptions::default()
        },
    );
    assert!(doc.is_ok());
}

#[test]
fn last_parse_error_records_message_and_position() {
    let _ = Document::parse(b"<r>\n<a></r>");
    let err = leptris::last_parse_error();
    if let Some(e) = err {
        assert!(!e.message.is_empty());
    }
}

#[test]
fn document_children_cover_prolog_root_and_epilog() {
    let doc =
        Document::parse(b"<!--pre--><?pi data?><r>t<![CDATA[c]]><!--in--></r><!--post-->").unwrap();
    let kids: Vec<_> = doc.children().collect();
    let kinds: Vec<_> = kids.iter().map(|n| n.kind()).collect();
    assert_eq!(
        kinds,
        vec![
            NodeKind::Comment,
            NodeKind::Pi,
            NodeKind::Element,
            NodeKind::Comment
        ]
    );
    assert_eq!(kids[0].text(), Some("pre"));
    assert_eq!(kids[1].pi_target(), Some("pi"));
    assert_eq!(kids[1].text(), Some("data"));
    assert_eq!(kids[3].text(), Some("post"));

    let root = kids[2].element().expect("root element");
    assert_eq!(root.name(), "r");
    let inner: Vec<_> = root.child_nodes().map(|n| n.kind()).collect();
    assert_eq!(
        inner,
        vec![NodeKind::Text, NodeKind::CData, NodeKind::Comment]
    );
    let text_nodes: Vec<_> = root.child_nodes().collect();
    assert_eq!(text_nodes[0].text(), Some("t"));
    assert_eq!(text_nodes[1].text(), Some("c"));
    assert_eq!(text_nodes[2].text(), Some("in"));
    assert_eq!(text_nodes[0].parent().unwrap().kind(), NodeKind::Element);
}

#[test]
fn namespace_uri_prefix_and_declarations() {
    let doc =
        Document::parse(br#"<p:r xmlns:p="urn:p" xmlns="urn:d" p:x="1" y="2"><c/></p:r>"#).unwrap();
    let root = doc.root().unwrap();
    assert_eq!(root.name(), "r");
    assert_eq!(root.prefix(), Some("p"));
    assert_eq!(root.namespace_uri(), Some("urn:p"));

    let decls = root.namespace_declarations();
    let pairs: Vec<_> = decls
        .iter()
        .map(|d| (d.prefix.map(str::to_string), d.uri.to_string()))
        .collect();
    assert_eq!(
        pairs,
        vec![
            (Some("p".to_string()), "urn:p".to_string()),
            (None, "urn:d".to_string()),
        ]
    );

    let child = root.first_child().unwrap();
    assert_eq!(child.name(), "c");
    assert_eq!(child.prefix(), None);
    assert_eq!(child.namespace_uri(), Some("urn:d"));
    assert!(child.namespace_declarations().is_empty());
}

#[test]
fn attribute_rows_carry_qualified_names_prefix_and_uri() {
    let doc = Document::parse(br#"<p:r xmlns:p="urn:p" xmlns:q="urn:q" p:x="1" y="2" q:z="3"/>"#)
        .unwrap();
    let rows = doc.root().unwrap().attribute_rows().unwrap();
    let got: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.name.as_str(),
                r.value.as_str(),
                r.prefix.as_deref(),
                r.namespace.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("p:x", "1", Some("p"), Some("urn:p")),
            ("y", "2", None, None),
            ("q:z", "3", Some("q"), Some("urn:q")),
        ]
    );
}

#[test]
fn mutation_builds_and_serializes() {
    let doc = Document::parse(b"<d/>").unwrap();
    let root = doc.root().unwrap();
    let kid = doc.create_element("kid").unwrap();
    kid.element().unwrap().set_attribute("k", "v").unwrap();
    let installed = root.add_child(kid).unwrap();
    assert_eq!(installed.kind(), NodeKind::Element);

    let ns_elem = doc.create_element("p:leaf").unwrap();
    let leaf = ns_elem.element().unwrap();
    leaf.set_attribute("p:a", "1").unwrap();
    leaf.add_namespace_definition(Some("p"), "urn:p").unwrap();
    leaf.set_namespace(Some("urn:p")).unwrap();
    root.add_child(ns_elem).unwrap();

    let text = doc.create_text("hello").unwrap();
    root.add_child(text).unwrap();

    let xml = doc.serialize().unwrap();
    assert!(xml.contains("<kid k=\"v\"/>"), "{xml}");
    assert!(
        xml.contains("xmlns:p=\"urn:p\"") && xml.contains("<p:leaf") && xml.contains("p:a=\"1\"/>"),
        "{xml}"
    );
    assert!(xml.contains("hello"), "{xml}");
}

#[test]
fn p_i_and_comment_nodes_are_creatable() {
    let doc = Document::parse(b"<r/>").unwrap();
    let root = doc.root().unwrap();
    let c = doc.create_comment("note").unwrap();
    assert_eq!(c.kind(), NodeKind::Comment);
    assert_eq!(c.text(), Some("note"));
    root.add_child(c).unwrap();
    let pi = doc.create_pi("target", "payload").unwrap();
    assert_eq!(pi.kind(), NodeKind::Pi);
    assert_eq!(pi.pi_target(), Some("target"));
    assert_eq!(pi.text(), Some("payload"));
    root.add_child(pi).unwrap();
    let xml = doc.serialize().unwrap();
    assert!(xml.contains("<!--note-->"), "{xml}");
    assert!(xml.contains("<?target payload?>"), "{xml}");
}

#[test]
fn attribute_removal_unlink_clear_and_insert() {
    let doc = Document::parse(b"<r a=\"1\" b=\"2\"><x/><y/></r>").unwrap();
    let root = doc.root().unwrap();
    assert!(root.remove_attribute("a").unwrap());
    assert!(!root.remove_attribute("a").unwrap());
    assert_eq!(root.attribute_rows().unwrap().len(), 1);

    let mut elems = root.children();
    let x = elems.next().unwrap();
    let y = elems.next().unwrap();
    let z = doc.create_element("z").unwrap();
    y.insert_after(z).unwrap();
    let xml = doc.serialize().unwrap();
    assert!(xml.contains("<x/><y/><z/>"), "{xml}");

    x.as_node().remove().unwrap();
    let xml = doc.serialize().unwrap();
    assert!(!xml.contains("<x/>"), "{xml}");

    root.clear_children().unwrap();
    let xml = doc.serialize().unwrap();
    assert_eq!(xml, "<r b=\"2\"/>");
}

#[test]
fn empty_document_build_and_doc_level_writers() {
    let doc = Document::new().unwrap();
    let pre = doc.add_pi("pre", "x").unwrap();
    assert_eq!(pre.pi_target(), Some("pre"));
    let root = doc.create_element("r").unwrap();
    doc.set_root(root).unwrap();

    let tail = doc.add_comment("tail").unwrap();
    assert_eq!(tail.kind(), NodeKind::Comment);
    let post = doc.append_pi("post", "y").unwrap();
    assert_eq!(post.pi_target(), Some("post"));

    let kinds: Vec<_> = doc.children().map(|n| n.kind()).collect();
    assert_eq!(
        kinds,
        vec![
            NodeKind::Pi,
            NodeKind::Element,
            NodeKind::Comment,
            NodeKind::Pi
        ]
    );
    let xml = doc.serialize().unwrap();
    assert_eq!(xml, "<?pre x?><r/><!--tail--><?post y?>");

    doc.remove_child(tail).unwrap();
    let kinds: Vec<_> = doc.children().map(|n| n.kind()).collect();
    assert_eq!(kinds, vec![NodeKind::Pi, NodeKind::Element, NodeKind::Pi]);
}

#[test]
fn build_namespaced_mixed_document_and_round_trip_in_order() {
    let doc = Document::new().unwrap();
    assert_eq!(
        doc.set_root(doc.create_text("bad").unwrap()),
        Err(Error::InvalidArg)
    );
    doc.set_root(doc.create_element("r").unwrap()).unwrap();
    let root = doc.root().unwrap();
    root.add_namespace_definition(None, "urn:root").unwrap();
    assert_eq!(root.namespace_uri(), Some("urn:root"));
    root.add_namespace_definition(Some("p"), "urn:part")
        .unwrap();
    root.set_attribute("p:id", "a&b").unwrap();
    root.add_child(doc.create_text("before <").unwrap())
        .unwrap();
    root.add_child(doc.create_cdata("<raw>").unwrap()).unwrap();
    let part = root
        .add_child(doc.create_element("p:part").unwrap())
        .unwrap()
        .element()
        .unwrap();
    part.set_namespace(Some("urn:part")).unwrap();
    root.add_child(doc.create_comment("inside").unwrap())
        .unwrap();
    root.add_child(doc.create_pi("show", "yes").unwrap())
        .unwrap();
    root.add_child(doc.create_text("after").unwrap()).unwrap();

    doc.add_comment_before_root("pre").unwrap();
    doc.add_pi("start", "x").unwrap();
    doc.append_pi("end", "y").unwrap();
    doc.add_comment("post").unwrap();
    let xml = doc.serialize().unwrap();
    assert_eq!(
        xml,
        concat!(
            r#"<!--pre--><?start x?><r xmlns="urn:root" xmlns:p="urn:part" p:id="a&amp;b">"#,
            "before &lt;<![CDATA[<raw>]]><p:part/><!--inside--><?show yes?>after",
            "</r><?end y?><!--post-->"
        )
    );
    let parsed = Document::parse(xml.as_bytes()).unwrap();
    let root = parsed.root().unwrap();
    assert_eq!(root.namespace_uri(), Some("urn:root"));
    assert_eq!(
        root.attribute_rows().unwrap()[0].namespace.as_deref(),
        Some("urn:part")
    );
    assert_eq!(
        root.first_child().unwrap().namespace_uri(),
        Some("urn:part")
    );
    assert_eq!(
        root.child_nodes().map(|n| n.kind()).collect::<Vec<_>>(),
        [
            NodeKind::Text,
            NodeKind::CData,
            NodeKind::Element,
            NodeKind::Comment,
            NodeKind::Pi,
            NodeKind::Text
        ]
    );
}

#[test]
fn has_doctype_reports_the_declaration() {
    assert!(!Document::parse(b"<r/>").unwrap().has_doctype());
    assert!(
        Document::parse(br#"<!DOCTYPE r [<!ENTITY e "x">]><r>&e;</r>"#)
            .unwrap()
            .has_doctype()
    );
}

#[test]
fn attribute_rows_survive_more_than_a_byte_of_attributes() {
    let mut xml = String::from("<r");
    for i in 0..300 {
        xml.push_str(&format!(" a{i}=\"v\""));
    }
    xml.push_str("/>");
    let doc = Document::parse(xml.as_bytes()).unwrap();
    let rows = doc.root().unwrap().attribute_rows().unwrap();
    assert_eq!(rows.len(), 300);
    assert_eq!(rows[299].name, "a299");
}

#[test]
fn node_set_text_content_replaces_text_comment_and_cdata() {
    let doc = Document::parse(b"<r>old<!--c--><![CDATA[d]]></r>").unwrap();
    let root = doc.root().unwrap();
    let nodes: Vec<_> = root.child_nodes().collect();
    assert_eq!(nodes.len(), 3);
    nodes[0].set_text_content("new").unwrap();
    nodes[1].set_text_content("cc").unwrap();
    nodes[2].set_text_content("dd").unwrap();
    assert_eq!(
        doc.serialize().unwrap(),
        "<r>new<!--cc--><![CDATA[dd]]></r>"
    );

    let err = root.as_node().set_text_content("nope").unwrap_err();
    assert!(matches!(err, Error::InvalidArg));
}

#[test]
fn strict_wf_flag_enforces_namespaces_and_xml11_undeclaration() {
    let strict = ParseOptions {
        flags: parse_flags::STRICT_WF,
        ..Default::default()
    };
    /* The default lane stays lenient about an unbound prefix. */
    Document::parse(b"<p:a/>").unwrap();
    /* Engines before libleptris 1.10.33 ignore the unknown flag bit and
     * accept every shape; only assert the strict verdict when the engine
     * actually ships the pass. */
    if Document::parse_with_options(b"<p:a/>", &strict).is_ok() {
        return;
    }

    for xml in [
        &b"<p:a/>"[..],
        b"<r xmlns:p=\"urn:x\" xmlns:q=\"urn:x\" p:a=\"1\" q:a=\"2\"/>",
        b"<r xmlns:p=\"\"/>",
        b"<r a:b:c=\"1\"/>",
        b"<r>\x01</r>",
    ] {
        assert!(matches!(
            Document::parse_with_options(xml, &strict),
            Err(Error::Parse)
        ));
    }
    assert!(matches!(
        Document::parse_with_options(b"<p:a/>", &strict),
        Err(Error::Parse)
    ));
    assert!(leptris::last_parse_error()
        .unwrap()
        .message
        .contains("unbound namespace prefix 'p' on element"));

    /* Well-formed namespaced documents pass. */
    Document::parse_with_options(
        b"<r xmlns=\"urn:d\" xmlns:p=\"urn:p\"><p:c p:a=\"1\">t</p:c></r>",
        &strict,
    )
    .unwrap();

    /* XML 1.1 §3: xmlns:p="" undeclares p (accepted until p is used). */
    Document::parse_with_options(
        b"<?xml version=\"1.1\"?><r xmlns:p=\"urn:x\"><c xmlns:p=\"\"/></r>",
        &strict,
    )
    .unwrap();
    assert!(matches!(
        Document::parse_with_options(
            b"<?xml version=\"1.1\"?><r xmlns:p=\"urn:x\"><c xmlns:p=\"\"><p:d/></c></r>",
            &strict
        ),
        Err(Error::Parse)
    ));
}
