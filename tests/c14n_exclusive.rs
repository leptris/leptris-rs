//! Exclusive C14N and node-set subset canonicalization faces
//! (leptris#183/#2499/#2507): the safe wrappers over
//! `leptris_c14n_canonicalize_ex` and
//! `leptris_c14n_canonicalize_nodeset`. The expectations mirror the
//! C engine's `test/serializer/test_c14n.cpp` (`C14n2507`,
//! `C14n2499`, `C14n2499Nodeset`).

use leptris::{
    c14n_canonicalize, c14n_canonicalize_ex, c14n_canonicalize_nodeset, C14NMode, C14NVersion,
    C14nNode, C14nNodeKind, Document, Element, Error,
};

/* ---- #2498/#2507: REC-xml-c14n11 §2.3 empty-default rendering ----
 * An explicit xmlns="" is not a namespace node unless it undeclares a
 * non-empty inherited default namespace. Both lanes omit a superfluous
 * empty default and render xmlns="" only as the undeclaration of a
 * non-empty binding an output ancestor rendered. */

#[test]
fn explicit_empty_default_omitted_inclusive() {
    let doc = Document::parse(b"<r xmlns=\"\"><a/></r>").expect("parses");
    let expected = "<r><a></a></r>";
    let out = c14n_canonicalize_ex(&doc, C14NVersion::V11, C14NMode::Canonical, &[], false)
        .expect("c14n");
    assert_eq!(out, expected);
    let plain = c14n_canonicalize(&doc, C14NVersion::V10).expect("c14n");
    assert_eq!(plain, expected);
    let excl = c14n_canonicalize_ex(&doc, C14NVersion::V10, C14NMode::Exclusive, &[], false)
        .expect("c14n");
    assert_eq!(excl, expected);
}

#[test]
fn canon_inclusive_example() {
    // <root><e xmlns=""/></root>: no ancestor carries a default
    // binding, so the explicit xmlns="" is superfluous and omitted on
    // every lane (libxml2 --c14n11 and canon's Canon::Xml::C14n agree).
    let doc = Document::parse(b"<root><e xmlns=\"\"/></root>").expect("parses");
    let out = c14n_canonicalize_ex(&doc, C14NVersion::V11, C14NMode::Canonical, &[], false)
        .expect("c14n");
    assert_eq!(out, "<root><e></e></root>");
    let excl = c14n_canonicalize_ex(&doc, C14NVersion::V11, C14NMode::Exclusive, &[], false)
        .expect("c14n");
    assert_eq!(excl, "<root><e></e></root>");
}

#[test]
fn w3c_33_e6_example() {
    // W3C C14N 1.1 §3.3 Start and End Tags example (e6..e9): e6's
    // explicit xmlns="" is in-scope-empty and omitted; e8's undeclares
    // e7's ietf default and is kept; e9's redundant empty default is
    // omitted while its xmlns:a rebind renders.
    let xml = concat!(
        "<doc>",
        "<e6 xmlns=\"\" xmlns:a=\"http://www.w3.org\">",
        "<e7 xmlns=\"http://www.ietf.org\">",
        "<e8 xmlns=\"\" xmlns:a=\"http://www.w3.org\">",
        "<e9 xmlns=\"\" xmlns:a=\"http://www.ietf.org\"/>",
        "</e8></e7></e6></doc>"
    );
    let doc = Document::parse(xml.as_bytes()).expect("parses");
    let out = c14n_canonicalize_ex(&doc, C14NVersion::V11, C14NMode::Canonical, &[], false)
        .expect("c14n");
    assert_eq!(
        out,
        concat!(
            "<doc>",
            "<e6 xmlns:a=\"http://www.w3.org\">",
            "<e7 xmlns=\"http://www.ietf.org\">",
            "<e8 xmlns=\"\">",
            "<e9 xmlns:a=\"http://www.ietf.org\"></e9>",
            "</e8></e7></e6></doc>"
        )
    );
}

#[test]
fn nested_undeclaration_kept() {
    let doc = Document::parse(b"<root xmlns=\"http://example.com\"><child xmlns=\"\"/></root>")
        .expect("parses");
    let expected = concat!(
        "<root xmlns=\"http://example.com\">",
        "<child xmlns=\"\"></child></root>"
    );
    let out = c14n_canonicalize_ex(&doc, C14NVersion::V11, C14NMode::Canonical, &[], false)
        .expect("c14n");
    assert_eq!(out, expected);
    let plain = c14n_canonicalize(&doc, C14NVersion::V10).expect("c14n");
    assert_eq!(plain, expected);
    // Exclusive: the undeclaration still renders (it drops a non-empty
    // binding an output ancestor rendered).
    let excl = c14n_canonicalize_ex(&doc, C14NVersion::V10, C14NMode::Exclusive, &[], false)
        .expect("c14n");
    assert_eq!(excl, expected);

    // An explicit xmlns="" whose in-scope default is ALREADY empty
    // (undeclared by the parent) is a redundant redeclaration and
    // stays omitted in the inclusive lane; the parent's undeclaration
    // itself still renders.
    let doc2 = Document::parse(b"<a xmlns=\"urn:a\"><b xmlns=\"\"><c xmlns=\"\"/></b></a>")
        .expect("parses");
    let out2 = c14n_canonicalize_ex(&doc2, C14NVersion::V11, C14NMode::Canonical, &[], false)
        .expect("c14n");
    assert_eq!(out2, "<a xmlns=\"urn:a\"><b xmlns=\"\"><c></c></b></a>");
}

#[test]
fn exclusive_default_namespace_rendering() {
    // exc-c14n §3.3/§3.4 namespace law on the examples from the spec.
    let cases: &[(&str, &str)] = &[
        // An unprefixed element visibly utilizes the default ns.
        (
            "<r xmlns=\"urn:d\"><c/></r>",
            "<r xmlns=\"urn:d\"><c></c></r>",
        ),
        // A prefixed element does not visibly utilize it.
        (
            "<a:r xmlns:a=\"urn:a\" xmlns=\"urn:d\"><a:c/></a:r>",
            "<a:r xmlns:a=\"urn:a\"><a:c></a:c></a:r>",
        ),
        // Undeclaring a non-empty rendered default renders xmlns="";
        // re-declaring below renders the new binding.
        (
            "<r xmlns=\"urn:d\"><c xmlns=\"\"><d xmlns=\"urn:d\"/></c></r>",
            "<r xmlns=\"urn:d\"><c xmlns=\"\"><d xmlns=\"urn:d\"></d></c></r>",
        ),
        // A superfluous empty default (in-scope already empty) is
        // omitted.
        (
            "<r xmlns=\"urn:d\"><c xmlns=\"\"><d/></c></r>",
            "<r xmlns=\"urn:d\"><c xmlns=\"\"><d></d></c></r>",
        ),
        ("<root><e xmlns=\"\"/></root>", "<root><e></e></root>"),
    ];
    for (xml, expected) in cases {
        let doc = Document::parse(xml.as_bytes()).expect("parses");
        let excl = c14n_canonicalize_ex(&doc, C14NVersion::V10, C14NMode::Exclusive, &[], false)
            .expect("c14n");
        assert_eq!(&excl, expected, "{xml}");
    }
}

/* ---- #2499: exclusive C14N InclusiveNamespaces PrefixList ---- */

fn excl_c14n_2499(xml: &str, prefixes: &[&str]) -> String {
    let doc = Document::parse(xml.as_bytes()).expect("parses");
    c14n_canonicalize_ex(&doc, C14NVersion::V10, C14NMode::Exclusive, prefixes, false)
        .expect("exclusive c14n")
}

#[test]
fn default_token_imports_default_namespace() {
    let xml = concat!(
        "<foo:Root xmlns:foo=\"http://example.org/foo\"",
        " xmlns=\"http://example.org/\"><foo:Bar/></foo:Root>"
    );
    assert_eq!(
        excl_c14n_2499(xml, &["#default"]),
        concat!(
            "<foo:Root xmlns=\"http://example.org/\"",
            " xmlns:foo=\"http://example.org/foo\">",
            "<foo:Bar></foo:Bar></foo:Root>"
        )
    );
}

#[test]
fn no_prefix_list_control_keeps_exclusive_law() {
    let xml = concat!(
        "<foo:Root xmlns:foo=\"http://example.org/foo\"",
        " xmlns=\"http://example.org/\"><foo:Bar/></foo:Root>"
    );
    assert_eq!(
        excl_c14n_2499(xml, &[]),
        concat!(
            "<foo:Root xmlns:foo=\"http://example.org/foo\">",
            "<foo:Bar></foo:Bar></foo:Root>"
        )
    );
}

#[test]
fn prefixed_token_force_includes_namespace() {
    let xml = "<root xmlns:a=\"urn:a\" xmlns:b=\"urn:b\"><child/></root>";
    // "a" is in scope but not visibly utilized: rendered at the apex;
    // the unlisted, unused "b" stays dropped.
    assert_eq!(
        excl_c14n_2499(xml, &["a"]),
        "<root xmlns:a=\"urn:a\"><child></child></root>"
    );
}

#[test]
fn prefixed_token_redundant_and_rebound_bindings() {
    let xml = concat!(
        "<foo:Root xmlns:foo=\"urn:foo\" xmlns:a=\"http://www.w3.org\">",
        "<foo:Bar xmlns:a=\"http://www.w3.org\" a:x=\"1\">",
        "<foo:Baz xmlns:a=\"http://www.ietf.org\"/>",
        "</foo:Bar></foo:Root>"
    );
    // The PrefixList token renders at the apex; the same binding on
    // foo:Bar is redundant and omitted; the rebinding on foo:Baz
    // renders the new URI.
    assert_eq!(
        excl_c14n_2499(xml, &["a"]),
        concat!(
            "<foo:Root xmlns:a=\"http://www.w3.org\" xmlns:foo=\"urn:foo\">",
            "<foo:Bar a:x=\"1\">",
            "<foo:Baz xmlns:a=\"http://www.ietf.org\"></foo:Baz>",
            "</foo:Bar></foo:Root>"
        )
    );
}

#[test]
fn space_separated_token_list() {
    // REC §4: the PrefixList is an NMTOKENS list — whitespace-
    // delimited tokens in one entry parse like separate entries.
    let xml = concat!(
        "<foo:Root xmlns:foo=\"urn:foo\" xmlns:a=\"urn:a\" xmlns=\"urn:d\">",
        "<foo:Bar/></foo:Root>"
    );
    assert_eq!(
        excl_c14n_2499(xml, &["#default a"]),
        concat!(
            "<foo:Root xmlns=\"urn:d\" xmlns:a=\"urn:a\"",
            " xmlns:foo=\"urn:foo\"><foo:Bar></foo:Bar></foo:Root>"
        )
    );
}

#[test]
fn token_not_in_scope_is_noop() {
    // "b" is declared nowhere: no declaration renders, no state is
    // poisoned for later declarations of the same prefix.
    let xml = "<root xmlns:a=\"urn:a\"><a:x xmlns:b=\"urn:b\"><b:y/></a:x></root>";
    // b IS declared on a:x: the apex no-ops, the declaration site
    // renders once.
    assert_eq!(
        excl_c14n_2499(xml, &["b", "nosuch"]),
        concat!(
            "<root><a:x xmlns:a=\"urn:a\" xmlns:b=\"urn:b\">",
            "<b:y></b:y></a:x></root>"
        )
    );
}

#[test]
fn nested_undeclaration_with_default_token() {
    // With #default the C14N default-namespace rule applies: the
    // nearest output ancestor's non-empty default is undeclared by
    // xmlns=""; a second explicit xmlns="" below is redundant.
    let xml = "<r xmlns=\"urn:x\"><c xmlns=\"\"><d xmlns=\"\"/></c></r>";
    assert_eq!(
        excl_c14n_2499(xml, &["#default"]),
        "<r xmlns=\"urn:x\"><c xmlns=\"\"><d></d></c></r>"
    );
}

#[test]
fn nested_undeclaration_at_prefixed_element() {
    // With #default an undeclaration renders on the element that
    // breaks the ancestor's default binding, even when that element
    // is prefixed; without #default the undeclaration surfaces at the
    // next unprefixed element (exclusive law).
    let xml = concat!(
        "<root xmlns=\"urn:x\"><a:mid xmlns:a=\"urn:a\" xmlns=\"\">",
        "<c/></a:mid></root>"
    );
    assert_eq!(
        excl_c14n_2499(xml, &["#default"]),
        concat!(
            "<root xmlns=\"urn:x\">",
            "<a:mid xmlns=\"\" xmlns:a=\"urn:a\"><c></c></a:mid></root>"
        )
    );
    assert_eq!(
        excl_c14n_2499(xml, &[]),
        concat!(
            "<root xmlns=\"urn:x\">",
            "<a:mid xmlns:a=\"urn:a\"><c xmlns=\"\"></c></a:mid></root>"
        )
    );
}

#[test]
fn superfluous_empty_default_with_default_token() {
    // No ancestor renders a default namespace, so the explicit
    // xmlns="" has nothing to undeclare and stays omitted.
    let xml = "<root><e xmlns=\"\"/></root>";
    assert_eq!(excl_c14n_2499(xml, &["#default"]), "<root><e></e></root>");
}

#[test]
fn prefix_rebinding_renders_without_prefix_list() {
    // exc-c14n redundant-declaration law without any PrefixList: a
    // prefix rebound below its rendered ancestor renders the new
    // binding.
    let xml = "<a:r xmlns:a=\"urn:a\"><a:c xmlns:a=\"urn:b\"><a:d/></a:c></a:r>";
    assert_eq!(
        excl_c14n_2499(xml, &[]),
        concat!(
            "<a:r xmlns:a=\"urn:a\"><a:c xmlns:a=\"urn:b\">",
            "<a:d></a:d></a:c></a:r>"
        )
    );
}

/* ---- #2499 part 2: leptris_c14n_canonicalize_nodeset ---- */

fn node_under_element(elem: Element<'_>, target: Element<'_>) -> bool {
    let mut current = Some(elem);
    while let Some(e) = current {
        if e == target {
            return true;
        }
        current = e.as_node().parent().and_then(|node| node.element());
    }
    false
}

#[test]
fn subtree_selection_matches_subtree_entry() {
    let xml = concat!(
        "<root xmlns:a=\"urn:a\" xmlns=\"urn:d\">",
        "<drop>nope<dinner/></drop>",
        "<keep a:attr=\"1\" plain=\"2\">hello<inner/>tail</keep>",
        "<drop2/></root>"
    );
    let doc = Document::parse(xml.as_bytes()).expect("parses");
    let root = doc.root().expect("root");
    let keep = root.child("keep").expect("keep");
    let mut filter = |node: C14nNode<'_>| -> bool {
        match node.kind() {
            C14nNodeKind::Element | C14nNodeKind::Namespace => {
                node.element().is_some_and(|e| node_under_element(e, keep))
            }
            C14nNodeKind::Attribute => true,
            C14nNodeKind::Text | C14nNodeKind::Comment | C14nNodeKind::Pi => node
                .node()
                .and_then(|n| n.parent())
                .and_then(|p| p.element())
                .is_some_and(|parent| node_under_element(parent, keep)),
        }
    };
    let out = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V10,
        C14NMode::Exclusive,
        &[],
        false,
        Some(&mut filter),
    )
    .expect("nodeset c14n");
    // Byte-identical to the whole-subtree entry's output: the
    // invisible ancestor's namespace context is resolved for the apex
    // node.
    assert_eq!(
        out,
        concat!(
            "<keep xmlns=\"urn:d\" xmlns:a=\"urn:a\"",
            " plain=\"2\" a:attr=\"1\">",
            "hello<inner></inner>tail</keep>"
        )
    );
}

#[test]
fn attribute_selection_filters_emitted_attributes() {
    let doc =
        Document::parse(b"<r a=\"1\" keep=\"yes\" b=\"2\"><x keep=\"no\"/></r>").expect("parses");
    let mut filter = |node: C14nNode<'_>| -> bool {
        match node.kind() {
            C14nNodeKind::Attribute => node.attribute_name().is_some_and(|name| name == "keep"),
            _ => true,
        }
    };
    let out = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V10,
        C14NMode::Exclusive,
        &[],
        false,
        Some(&mut filter),
    )
    .expect("nodeset c14n");
    assert_eq!(out, "<r keep=\"yes\"><x keep=\"no\"></x></r>");
}

#[test]
fn attribute_node_views() {
    let doc = Document::parse(b"<r xmlns:a=\"urn:a\" a:x=\"1\" plain=\"2\"/>").expect("parses");
    let mut seen: Vec<(Option<String>, Option<String>, Option<String>)> = Vec::new();
    let mut filter = |node: C14nNode<'_>| -> bool {
        if node.kind() == C14nNodeKind::Attribute {
            assert!(node.node().is_none(), "attribute handles are not nodes");
            assert!(node.element().is_none());
            seen.push((
                node.attribute_name().map(str::to_owned),
                node.namespace_prefix().map(str::to_owned),
                node.attribute_namespace_uri().map(str::to_owned),
            ));
        }
        true
    };
    let out = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V10,
        C14NMode::Exclusive,
        &[],
        false,
        Some(&mut filter),
    )
    .expect("nodeset c14n");
    assert_eq!(out, "<r xmlns:a=\"urn:a\" plain=\"2\" a:x=\"1\"></r>");
    seen.sort();
    assert_eq!(
        seen,
        vec![
            (Some("a:x".into()), Some("a".into()), Some("urn:a".into())),
            (Some("plain".into()), None, None),
        ]
    );
}

#[test]
fn namespace_callback_omits_declaration() {
    let doc = Document::parse(b"<r xmlns:a=\"urn:a\"><x/></r>").expect("parses");
    let full = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V10,
        C14NMode::Exclusive,
        &["a"],
        false,
        None,
    )
    .expect("nodeset c14n");
    assert_eq!(full, "<r xmlns:a=\"urn:a\"><x></x></r>");

    let mut filter = |node: C14nNode<'_>| -> bool {
        if node.kind() == C14nNodeKind::Namespace {
            // A namespace node's handle is its owning element's node
            // handle.
            assert!(node.element().is_some());
            assert!(node.node().and_then(|n| n.element()) == node.element());
        }
        !(node.kind() == C14nNodeKind::Namespace && node.namespace_prefix() == Some("a"))
    };
    let filtered = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V10,
        C14NMode::Exclusive,
        &["a"],
        false,
        Some(&mut filter),
    )
    .expect("nodeset c14n");
    assert_eq!(filtered, "<r><x></x></r>");
}

#[test]
fn namespace_callback_default_namespace_has_no_prefix() {
    let doc = Document::parse(b"<r xmlns=\"urn:d\"><c/></r>").expect("parses");
    let mut filter = |node: C14nNode<'_>| -> bool {
        !(node.kind() == C14nNodeKind::Namespace && node.namespace_prefix().is_none())
    };
    let filtered = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V10,
        C14NMode::Exclusive,
        &["#default"],
        false,
        Some(&mut filter),
    )
    .expect("nodeset c14n");
    assert_eq!(filtered, "<r><c></c></r>");
}

#[test]
fn null_callback_matches_extended_entry() {
    let xml = "<?pi d?><a:r xmlns:a=\"urn:a\" xmlns=\"urn:d\"><a:c/></a:r><?end?>";
    let doc = Document::parse(xml.as_bytes()).expect("parses");
    let whole = c14n_canonicalize_ex(&doc, C14NVersion::V10, C14NMode::Exclusive, &[], false)
        .expect("c14n");
    let nodeset = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V10,
        C14NMode::Exclusive,
        &[],
        false,
        None,
    )
    .expect("nodeset c14n");
    assert_eq!(nodeset, whole);
    assert_eq!(
        nodeset,
        "<?pi d?>\n<a:r xmlns:a=\"urn:a\"><a:c></a:c></a:r>\n<?end?>"
    );
}

#[test]
fn nodeset_rejects_canonical_mode() {
    let doc = Document::parse(b"<r><a/></r>").expect("parses");
    let out = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V10,
        C14NMode::Canonical,
        &[],
        false,
        None,
    );
    assert_eq!(out, Err(Error::InvalidArg));
}

#[test]
fn filter_panic_is_caught_and_omits_the_node() {
    let doc = Document::parse(b"<r a=\"1\"/>").expect("parses");
    let mut filter = |node: C14nNode<'_>| -> bool {
        if node.kind() == C14nNodeKind::Attribute {
            panic!("filter boom");
        }
        true
    };
    let out = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V10,
        C14NMode::Exclusive,
        &[],
        false,
        Some(&mut filter),
    )
    .expect("nodeset c14n");
    assert_eq!(out, "<r></r>");
}

#[test]
fn comments_follow_with_comments_and_filter() {
    let doc = Document::parse(b"<r><!-- c --><a/></r>").expect("parses");
    let kept =
        c14n_canonicalize_nodeset(&doc, C14NVersion::V11, C14NMode::Exclusive, &[], true, None)
            .expect("nodeset c14n");
    assert_eq!(kept, "<r><!-- c --><a></a></r>");
    let stripped = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V11,
        C14NMode::Exclusive,
        &[],
        false,
        None,
    )
    .expect("nodeset c14n");
    assert_eq!(stripped, "<r><a></a></r>");
    let mut filter = |node: C14nNode<'_>| node.kind() != C14nNodeKind::Comment;
    let filtered = c14n_canonicalize_nodeset(
        &doc,
        C14NVersion::V11,
        C14NMode::Exclusive,
        &[],
        true,
        Some(&mut filter),
    )
    .expect("nodeset c14n");
    assert_eq!(filtered, "<r><a></a></r>");
}

#[test]
fn prefix_list_rejects_interior_nul() {
    let doc = Document::parse(b"<r/>").expect("parses");
    assert_eq!(
        c14n_canonicalize_ex(
            &doc,
            C14NVersion::V10,
            C14NMode::Exclusive,
            &["a\0b"],
            false,
        ),
        Err(Error::InvalidArg)
    );
}
