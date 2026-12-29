//! The diff and descriptor-plan faces (leptris-rs#151):
//! `diff::open`/`Diff::ops` and `plan::Descriptor::build` /
//! `descriptor.walk(&doc)`.

use leptris::diff::{self, DiffOpKind, Options};
use leptris::plan::{Descriptor, NodeSpec};
use leptris::Document;

/* ---------------- diff ---------------- */

#[test]
fn diff_enumerates_the_edit_script_in_document_order() {
    let a = Document::parse(b"<r><item><price>3</price></item><note>keep</note></r>").expect("a");
    let b = Document::parse(b"<r><item><price>4</price></item><extra/></r>").expect("b");

    let d = diff::open(&a, &b, Options::default()).expect("diff");
    assert_eq!(d.len(), 3);
    assert!(!d.is_empty());

    let ops = d.ops();
    assert_eq!(
        ops,
        vec![
            diff::Op {
                kind: DiffOpKind::UpdateText,
                name: String::new(),
                path: "/r/item/price".to_string(),
                before: "3".to_string(),
                after: "4".to_string(),
            },
            diff::Op {
                kind: DiffOpKind::Delete,
                name: "note".to_string(),
                path: "/r/note[1]".to_string(),
                before: String::new(),
                after: String::new(),
            },
            diff::Op {
                kind: DiffOpKind::Insert,
                name: "extra".to_string(),
                path: "/r/extra[1]".to_string(),
                before: String::new(),
                after: String::new(),
            },
        ]
    );

    // The engine's own line-per-op text form.
    let text = d.serialize().expect("serialize");
    assert!(text.contains("~ /r/item/price \"3\" -> \"4\""), "{text}");
    assert!(text.contains("x /r/note[1] <note>"), "{text}");
    assert!(text.contains("+ /r/extra[1] <extra>"), "{text}");
    assert_eq!(d.to_string(), text, "Display rides the engine form");
}

#[test]
fn diff_attribute_updates_carry_name_and_both_sides() {
    let a = Document::parse(b"<r><e k='1' gone='x'/></r>").expect("a");
    let b = Document::parse(b"<r><e k='2' added='y'/></r>").expect("b");
    let ops = diff::open(&a, &b, Options::default()).expect("diff").ops();
    assert_eq!(ops.len(), 3);
    assert!(ops
        .iter()
        .all(|op| op.kind == DiffOpKind::UpdateAttr && op.path == "/r/e"));
    let k = ops.iter().find(|op| op.name == "k").expect("k update");
    assert_eq!((k.before.as_str(), k.after.as_str()), ("1", "2"));
    let added = ops.iter().find(|op| op.name == "added").expect("added");
    assert_eq!((added.before.as_str(), added.after.as_str()), ("", "y"));
    let gone = ops.iter().find(|op| op.name == "gone").expect("gone");
    assert_eq!((gone.before.as_str(), gone.after.as_str()), ("x", ""));
}

#[test]
fn diff_identical_trees_have_no_ops_and_whitespace_is_a_flag() {
    let a = Document::parse(b"<r><a>  </a></r>").expect("a");
    let same = Document::parse(b"<r><a>  </a></r>").expect("same");
    let b = Document::parse(b"<r><a/></r>").expect("b");

    // Identical trees: zero ops (the digest-pruned fast path).
    let d = diff::open(&a, &same, Options::default()).expect("diff");
    assert!(d.is_empty());
    assert!(diff::identical(&a, &same, Options::default()).expect("identical"));

    // Whitespace-only text nodes are present by default, absent with
    // ignore_ws_text.
    assert_eq!(
        diff::open(&a, &b, Options::default()).expect("diff").len(),
        2,
        "one delete + one insert for the dropped text"
    );
    assert!(diff::identical(
        &a,
        &b,
        Options {
            ignore_ws_text: true
        }
    )
    .expect("identical"));
    assert!(diff::open(
        &a,
        &b,
        Options {
            ignore_ws_text: true
        }
    )
    .expect("diff")
    .ops()
    .is_empty());
}

#[test]
fn diff_op_at_out_of_range_is_none() {
    let a = Document::parse(b"<r/>").expect("a");
    let d = diff::open(&a, &a, Options::default()).expect("diff");
    assert!(d.op(0).is_none());
    assert!(d.ops().is_empty());
}

/* ---------------- descriptor plan ---------------- */

fn catalog_doc() -> Document {
    Document::parse(
        b"<catalog version='1'>\
            <item id='a'><title>Alpha</title></item>\
            <item id='b'><title>Beta</title></item>\
          </catalog>",
    )
    .expect("parses")
}

#[test]
fn plan_descriptor_builds_and_walks_a_nested_shape() {
    let descriptor = Descriptor::build(NodeSpec::new("catalog").attr("version", 1).nested(
        "item",
        NodeSpec::new("item").attr("id", 2).scalar("title", 3),
    ))
    .expect("descriptor build");

    let doc = catalog_doc();
    let walk = descriptor.walk(&doc).expect("walk");

    // The walk root binds the context element's attributes.
    assert_eq!(walk.kind(), leptris::plan::ValueKind::Element);
    assert_eq!(walk.attribute("version"), Some("1"));
    assert_eq!(walk.name(), None, "no child row bound the root");
    assert_eq!(walk.type_tag(), 0);

    // One value per matching child, in document order.
    assert_eq!(walk.len(), 2);
    let first = walk.at(0).expect("first item");
    assert_eq!(first.kind(), leptris::plan::ValueKind::Element);
    assert_eq!(first.name(), Some("item"));
    assert_eq!(first.attribute("id"), Some("a"));
    assert_eq!(first.len(), 1);
    let title = first.at(0).expect("title");
    assert_eq!(title.kind(), leptris::plan::ValueKind::Scalar);
    assert_eq!(title.name(), Some("title"));
    assert_eq!(title.type_tag(), 3);
    assert_eq!(title.string(), Some("Alpha"));
    assert_eq!(
        walk.at(1)
            .and_then(|v| v.attribute("id").map(str::to_owned)),
        Some("b".to_string())
    );
    assert!(walk.at(2).is_none(), "only two matching children");
}

#[test]
fn plan_child_row_type_tag_echoes_on_nested_values() {
    // The child row's type_tag is stamped on every value the nested
    // plan produces (the plan-level `tag` is the pointer row's tag).
    let descriptor = Descriptor::build(NodeSpec::new("catalog").child(
        "item",
        7,
        leptris::plan::Child::Nested(NodeSpec::new("item").attr("id", 2).scalar("title", 3)),
    ))
    .expect("descriptor build");
    let walk = descriptor.walk(&catalog_doc()).expect("walk");
    let item = walk.at(0).expect("item");
    assert_eq!(item.type_tag(), 7);
    assert_eq!(item.name(), Some("item"));
}

#[test]
fn plan_collection_raw_and_scalar_rows() {
    // A collection row emits ONE value carrying every match; each
    // member is the matching element's TEXT content and echoes the
    // row's wire name and type_tag (#1113).
    let tags = Document::parse(b"<r><t>one</t><t>two</t><t>three</t></r>").expect("parses");
    let collection = Descriptor::build(NodeSpec::new("r").collection("t", 7)).expect("build");
    let walk = collection.walk(&tags).expect("walk");
    assert_eq!(walk.len(), 1);
    let bucket = walk.at(0).expect("collection value");
    assert_eq!(bucket.kind(), leptris::plan::ValueKind::Collection);
    assert_eq!(bucket.name(), Some("t"));
    assert_eq!(bucket.type_tag(), 7);
    assert_eq!(bucket.len(), 3);
    let member = bucket.at(0).expect("first member");
    assert_eq!(member.kind(), leptris::plan::ValueKind::Scalar);
    assert_eq!(member.name(), Some("t"));
    assert_eq!(member.type_tag(), 7);
    assert_eq!(member.string(), Some("one"));
    assert_eq!(
        bucket.at(2).and_then(|v| v.string().map(str::to_owned)),
        Some("three".to_string())
    );

    // A raw row serializes the subtree verbatim.
    let raw = Descriptor::build(NodeSpec::new("catalog").raw("item")).expect("build");
    let walk = raw.walk(&catalog_doc()).expect("walk");
    assert_eq!(walk.len(), 2, "a raw row emits one value per match");
    let v = walk.at(0).expect("raw value");
    assert_eq!(v.kind(), leptris::plan::ValueKind::Raw);
    assert_eq!(
        v.string(),
        Some("<item id=\"a\"><title>Alpha</title></item>")
    );

    // A scalar row reads the text content (here of the first title).
    let scalar = Descriptor::build(
        NodeSpec::new("catalog").nested("item", NodeSpec::new("item").scalar("title", 0)),
    )
    .expect("build");
    let walk = scalar.walk(&catalog_doc()).expect("walk");
    let second = walk.at(1).expect("second item");
    assert_eq!(
        second.at(0).and_then(|t| t.string().map(str::to_owned)),
        Some("Beta".to_string())
    );
}

#[test]
fn plan_wildcard_binds_the_unmatched_remainder() {
    // The wildcard row binds every element child no named row bound:
    // one collection echoing the row's name and type_tag.
    let descriptor = Descriptor::build(
        NodeSpec::new("catalog")
            .scalar("title", 0)
            .wildcard("rest", 9),
    )
    .expect("build");
    let walk = descriptor.walk(&catalog_doc()).expect("walk");
    let rest = walk.at(0).expect("first bound row value");
    assert_eq!(rest.kind(), leptris::plan::ValueKind::Collection);
    assert_eq!(rest.name(), Some("rest"));
    assert_eq!(rest.type_tag(), 9);
    assert_eq!(rest.len(), 2, "both items landed in the remainder");
}

#[test]
fn plan_walk_subtree_rejects_a_foreign_element() {
    let plan = Descriptor::build(NodeSpec::new("row")).unwrap();
    let doc = Document::parse(b"<row/>").unwrap();
    let foreign = Document::parse(b"<row/>").unwrap();
    assert!(matches!(
        plan.walk_subtree(&doc, &foreign.root().unwrap()),
        Err(leptris::Error::InvalidArg)
    ));
}

#[test]
fn plan_walk_subtree_roots_the_plan_at_the_element() {
    let item_descriptor =
        Descriptor::build(NodeSpec::new("item").attr("id", 2).scalar("title", 3)).expect("build");
    let doc = catalog_doc();
    let items = doc.xpath("//item").expect("xpath");
    let element = items.element(0).expect("first item");
    let walk = item_descriptor
        .walk_subtree(&doc, &element)
        .expect("subtree walk");
    assert_eq!(walk.attribute("id"), Some("a"));
    assert_eq!(
        walk.at(0).and_then(|t| t.string().map(str::to_owned)),
        Some("Alpha".to_string())
    );
}

#[test]
fn plan_predicates_filter_rows() {
    // A child-row predicate binds only children whose attribute
    // matches; the same-name sibling rows partition the matches.
    let descriptor = Descriptor::build(
        NodeSpec::new("catalog")
            .child_row(
                leptris::plan::ChildRow::new("item", 1, leptris::plan::Child::Scalar)
                    .predicate("id", "a"),
            )
            .child_row(
                leptris::plan::ChildRow::new("item", 2, leptris::plan::Child::Scalar)
                    .predicate("id", "b"),
            ),
    )
    .expect("build");
    let walk = descriptor.walk(&catalog_doc()).expect("walk");
    // One value per row that matched; each carries its own tag.
    assert_eq!(walk.len(), 2);
    assert_eq!(walk.at(0).map(|v| v.type_tag()), Some(1));
    assert_eq!(walk.at(1).map(|v| v.type_tag()), Some(2));
}

#[test]
fn plan_walk_needs_a_document_root() {
    // The root plan applies to the document element; a document
    // without one is refused before the engine runs.
    let descriptor = Descriptor::build(NodeSpec::new("r")).expect("build");
    let empty = Document::new().expect("empty document");
    assert!(matches!(
        descriptor.walk(&empty),
        Err(leptris::Error::InvalidArg)
    ));
}
