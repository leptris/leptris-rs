//! The transform faces (leptris-rs#151): XSLT 1.0 (`xslt::Stylesheet`),
//! XSLT 3.0 (`xslt30::Stylesheet`) and XQuery (`xquery::Query` /
//! `xquery::eval`) — compile once, transform many, results as owned
//! documents or borrowed XPath results.

use leptris::xquery::Query;
use leptris::xslt::Stylesheet;
use leptris::xslt30;
use leptris::{Document, Error};

const SRC: &[u8] = b"<r><item v='1'>alpha</item><item v='5'>beta</item></r>";

/* ---------------- XSLT 1.0 ---------------- */

#[test]
fn xslt_apply_returns_the_result_tree_as_a_document() {
    let style = Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
          <xsl:template match="/"><out total="{count(//item)}">
            <xsl:for-each select="//item"><k><xsl:value-of select="."/></k></xsl:for-each>
          </out></xsl:template>
        </xsl:stylesheet>"#,
    )
    .expect("compile");
    let doc = Document::parse(SRC).expect("parses");
    let result = style.apply(&doc).expect("transform");

    // The result is a document like any other: walk it, query it.
    let root = result.root().expect("result root");
    assert_eq!(root.name(), "out");
    assert_eq!(root.attribute("total"), Some("2"));
    assert_eq!(root.child_count(), 2);
    assert_eq!(root.child("k").and_then(|k| k.text()), Some("alpha"));
    assert_eq!(result.xpath("count(//k)").expect("xpath").number(), 2.0);
    assert_eq!(
        result.serialize().expect("serialize"),
        "<out total=\"2\"><k>alpha</k><k>beta</k></out>"
    );
}

#[test]
fn xslt_one_compiled_stylesheet_applies_to_many_documents() {
    let style = Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
          <xsl:template match="/"><n><xsl:value-of select="count(//item)"/></n></xsl:template>
        </xsl:stylesheet>"#,
    )
    .expect("compile");
    for (xml, expected) in [
        (&b"<r><item/></r>"[..], "1"),
        (&b"<r><item/><item/><item/></r>"[..], "3"),
        (&b"<r/>"[..], "0"),
    ] {
        let doc = Document::parse(xml).expect("parses");
        let out = style.apply(&doc).expect("transform");
        assert_eq!(out.root().and_then(|r| r.text()), Some(expected));
    }
}

#[test]
fn xslt_params_bind_expressions_and_keep_defaults() {
    let style = Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
          <xsl:param name="who" select="'world'"/>
          <xsl:template match="/"><out><xsl:value-of select="$who"/></out></xsl:template>
        </xsl:stylesheet>"#,
    )
    .expect("compile");
    let doc = Document::parse(SRC).expect("parses");

    // Unbound params keep their declared defaults.
    assert_eq!(
        style
            .apply(&doc)
            .expect("transform")
            .root()
            .and_then(|r| r.text()),
        Some("world")
    );
    // A caller value REPLACES the default; string literals are
    // pre-quoted (the libxslt convention).
    assert_eq!(
        style
            .apply_with_params(&doc, &[("who", "'leptris'")])
            .expect("transform")
            .root()
            .and_then(|r| r.text()),
        Some("leptris")
    );
    // Values are EXPRESSIONS: this one reads the source document.
    assert_eq!(
        style
            .apply_with_params(&doc, &[("who", "count(//item)")])
            .expect("transform")
            .root()
            .and_then(|r| r.text()),
        Some("2")
    );
    // The same lane on the string entry.
    assert!(style
        .apply_string_with_params(&doc, &[("who", "'x'")])
        .expect("string transform")
        .contains("<out>x</out>"));
}

#[test]
fn xslt_apply_string_keeps_top_level_fragments() {
    // The tree API flattens top-level text; the string entry does not.
    let style = Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
          <xsl:template match="/">pre<xsl:value-of select="count(//item)"/>post</xsl:template>
        </xsl:stylesheet>"#,
    )
    .expect("compile");
    let doc = Document::parse(SRC).expect("parses");
    let out = style.apply_string(&doc).expect("string transform");
    assert!(out.contains("pre2post"), "serialized: {out}");
}

#[test]
fn xslt_stylesheet_that_will_not_compile_is_an_error() {
    // A stylesheet that is not well-formed XML...
    assert!(matches!(
        Stylesheet::compile(b"<xsl:stylesheet"),
        Err(Error::Xpath)
    ));
    // ...one that is not a stylesheet at all...
    assert!(Stylesheet::compile(b"<r/>").is_err());
    // ...and one with a construct the processor rejects (a catch that
    // is not a child of xsl:try — XTSE0010).
    assert!(Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
          <xsl:template match="/"><xsl:try><ok/></xsl:try><xsl:catch><c/></xsl:catch></xsl:template>
        </xsl:stylesheet>"#
    )
    .is_err());
    // A transform whose param expression will not compile fails too.
    let style = Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
          <xsl:param name="p" select="1"/>
          <xsl:template match="/"><o><xsl:value-of select="$p"/></o></xsl:template>
        </xsl:stylesheet>"#,
    )
    .expect("compile");
    let doc = Document::parse(SRC).expect("parses");
    assert!(style.apply_with_params(&doc, &[("p", "count(")]).is_err());
}

/* ---------------- XSLT 3.0 ---------------- */

#[test]
fn xslt30_conditional_expressions_evaluate() {
    let style = xslt30::Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0">
          <xsl:template match="/"><o>
            <xsl:value-of select="if (count(//i) > 1) then 'many' else 'few'"/>
          </o></xsl:template>
        </xsl:stylesheet>"#,
    )
    .expect("compile");
    let text = |xml: &[u8]| {
        style
            .apply(&Document::parse(xml).expect("parses"))
            .expect("transform")
            .root()
            .and_then(|r| r.text().map(str::to_owned))
    };
    assert_eq!(text(b"<r><i>a</i><i>b</i></r>"), Some("many".to_string()));
    assert_eq!(text(b"<r><i>a</i></r>"), Some("few".to_string()));
}

#[test]
fn xslt30_iterate_and_for_expressions_run() {
    let iterate = xslt30::Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0">
          <xsl:template match="/"><o>
            <xsl:iterate select="//i"><k><xsl:value-of select="."/></k></xsl:iterate>
          </o></xsl:template>
        </xsl:stylesheet>"#,
    )
    .expect("compile");
    let doc = Document::parse(b"<r><i>a</i><i>b</i></r>").expect("parses");
    let result = iterate.apply(&doc).expect("transform");
    assert_eq!(
        result.serialize().expect("serialize"),
        "<o><k>a</k><k>b</k></o>"
    );

    let for_return = xslt30::Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0">
          <xsl:template match="/"><o>
            <xsl:value-of select="string-join(for $i in (1 to 3) return concat('n', $i), ',')"/>
          </o></xsl:template>
        </xsl:stylesheet>"#,
    )
    .expect("compile");
    let doc = Document::parse(b"<r/>").expect("parses");
    assert_eq!(
        for_return
            .apply(&doc)
            .expect("transform")
            .root()
            .and_then(|r| r.text()),
        Some("n1,n2,n3")
    );
}

#[test]
fn xslt30_try_catch_catches_a_dynamic_error() {
    let style = xslt30::Stylesheet::compile(
        br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0">
          <xsl:template match="/"><o>
            <xsl:try><xsl:value-of select="error('boom')"/>
              <xsl:catch><caught><xsl:value-of select="$err:description"/></caught></xsl:catch>
            </xsl:try>
          </o></xsl:template>
        </xsl:stylesheet>"#,
    )
    .expect("compile");
    let doc = Document::parse(b"<r/>").expect("parses");
    let result = style.apply(&doc).expect("transform");
    let caught = result
        .root()
        .and_then(|r| r.child("caught"))
        .expect("caught");
    assert_eq!(caught.text(), Some("boom"));
}

/* ---------------- XQuery ---------------- */

#[test]
fn xquery_eval_runs_a_flwor_and_reads_the_sequence() {
    let doc = Document::parse(SRC).expect("parses");

    // A FLWOR body yields the sequence channel: one text item per
    // bound item.
    let values = leptris::xquery::eval(
        &doc,
        "for $i in //item where $i/@v > 1 order by $i/@v descending return string($i)",
    )
    .expect("eval");
    assert_eq!(values.to_string(), "beta");

    let each = leptris::xquery::eval(&doc, "for $i in //item return $i/@v").expect("eval");
    assert_eq!(each.len(), 2);
    assert_eq!(each.node_value(0), Some("1"));
    assert_eq!(each.node_value(1), Some("5"));

    // Plain expressions keep their XPath result type.
    assert_eq!(
        leptris::xquery::eval(&doc, "count(//item)")
            .expect("eval")
            .number(),
        2.0
    );
    assert_eq!(
        leptris::xquery::eval(&doc, "let $x := 2 return $x * 21")
            .expect("eval")
            .number(),
        42.0
    );
    // ...and a node sequence reads as nodes.
    let items = leptris::xquery::eval(&doc, "//item").expect("eval");
    assert_eq!(items.len(), 2);
    assert_eq!(items.element(0).map(|e| e.name()), Some("item"));
}

#[test]
fn xquery_query_compiles_once_and_evaluates_many() {
    let query =
        Query::compile("declare function local:dbl($x) { $x * 2 }; local:dbl(4)").expect("compile");
    let a = Document::parse(b"<r/>").expect("parses");
    let b = Document::parse(b"<s/>").expect("parses");
    assert_eq!(query.eval(&a).expect("eval").number(), 8.0);
    assert_eq!(query.eval(&b).expect("eval").number(), 8.0);

    let counter = Query::compile("count(//item)").expect("compile");
    assert_eq!(
        counter
            .eval(&Document::parse(SRC).expect("parses"))
            .expect("eval")
            .number(),
        2.0
    );
    assert_eq!(
        counter
            .eval(&Document::parse(b"<r/>").expect("parses"))
            .expect("eval")
            .number(),
        0.0
    );
}

#[test]
fn xquery_external_variables_bind_through_params() {
    let doc = Document::parse(SRC).expect("parses");
    let query =
        Query::compile("declare variable $mult external; count(//item) * $mult").expect("compile");

    // An external with neither a binding nor a default fails.
    assert!(matches!(query.eval(&doc), Err(Error::Xpath)));

    // Values are XPath EXPRESSIONS (QT3 <param select> semantics).
    assert_eq!(
        query
            .eval_with_params(&doc, &[("mult", "21")])
            .expect("eval")
            .number(),
        42.0
    );
    assert_eq!(
        query
            .eval_with_params(&doc, &[("mult", "2 + 2")])
            .expect("eval")
            .number(),
        8.0
    );
}

#[test]
fn xquery_query_that_will_not_compile_is_an_error() {
    assert!(matches!(Query::compile("for $x in "), Err(Error::Xpath)));
    // NUL bytes cannot cross the C boundary
    assert!(matches!(
        Query::compile("count(/\0)"),
        Err(Error::InvalidArg)
    ));
    // A prolog the engine refuses
    assert!(Query::compile("declare variable $x := ; $x").is_err());
}
