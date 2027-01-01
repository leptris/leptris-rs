//! XSLT 3.0 schema-aware compile options and transform-scoped
//! extension functions (leptris#2685 / leptris#2693, engine v1.10.35).
//!
//! The extension-function API wraps the C `leptris_xslt_register_function*`
//! hooks: closures called from XSLT select / predicate / AVT, typed
//! arguments, focus, namespace bindings, per-transform state and error
//! propagation. The schema-aware API wraps `leptris_xslt_parse_ex`,
//! `leptris_xslt_is_schema_aware` and `leptris_xslt_validate_source`.

use leptris::xslt::{CompileOptions, FnArgKind, FnError, FnReturn, Stylesheet, ValidationMode};
use leptris::{Document, Error, NodeKind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const KXSL: &str = "xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\"";
const EXT: &str = "urn:leptris:test:ext";

fn sheet(body: &str) -> Vec<u8> {
    format!(
        "<xsl:stylesheet {KXSL} xmlns:my=\"{EXT}\" exclude-result-prefixes=\"my\" version=\"3.0\">{body}</xsl:stylesheet>"
    )
    .into_bytes()
}

fn parse(xml: &[u8]) -> Document {
    Document::parse(xml).expect("source parses")
}

/* ---------------- extension functions ---------------- */

#[test]
fn extension_function_callable_from_value_of_predicate_and_avt() {
    let xsl = sheet(
        "<xsl:template match=\"/\"><out sum=\"{my:double(21)}\">\
         <xsl:value-of select=\"my:double(count(//item))\"/>\
         <xsl:for-each select=\"//item[my:is-big(.)]\"><big><xsl:value-of select=\".\"/></big></xsl:for-each>\
         </out></xsl:template>",
    );
    let mut style = Stylesheet::compile(&xsl).expect("compile");
    style
        .register_function(EXT, "double", 1, 1, |call| {
            let n = call.arg_number(0).unwrap_or(f64::NAN);
            Ok(FnReturn::Number(n * 2.0))
        })
        .expect("register double");
    style
        .register_function(EXT, "is-big", 1, 1, |call| {
            // XPath string value of the context item node.
            let n: f64 = call
                .arg_string(0)
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0.0);
            Ok(FnReturn::Boolean(n >= 3.0))
        })
        .expect("register is-big");
    let doc = parse(b"<r><item>1</item><item>5</item><item>2</item></r>");
    let out = style.apply_string(&doc).expect("apply");
    assert!(out.contains("sum=\"42\""), "out: {out}");
    assert!(out.contains(">6<big>5</big>"), "out: {out}");
}

#[test]
fn argument_accessors_and_focus_are_exposed() {
    let xsl = sheet(
        "<xsl:template match=\"/\"><out>\
         <xsl:value-of select=\"my:describe(42, true(), 'txt', //item)\"/>\
         <xsl:text>|</xsl:text>\
         <xsl:value-of select=\"count(//item[my:second()])\"/>\
         </out></xsl:template>",
    );
    let mut style = Stylesheet::compile(&xsl).expect("compile");
    style
        .register_function(EXT, "describe", 4, 4, |call| {
            assert_eq!(call.arg_count(), 4);
            assert_eq!(
                call.arg_kind(0),
                FnArgKind::Number,
                "arg 0 kind: {:?}",
                call.arg_kind(0)
            );
            assert_eq!(call.arg_number(0), Some(42.0));
            assert_eq!(call.arg_kind(1), FnArgKind::Boolean);
            assert_eq!(call.arg_boolean(1), Some(true));
            assert_eq!(call.arg_kind(2), FnArgKind::String);
            assert_eq!(call.arg_string(2), Some("txt"));
            assert_eq!(call.arg_item_count(2), 1);
            assert_eq!(call.arg_item_string(2, 0), Some("txt"));
            assert_eq!(call.arg_kind(3), FnArgKind::NodeSet);
            assert_eq!(call.arg_node_count(3), 2);
            let nodes = call.arg_nodes(3);
            assert_eq!(nodes.len(), 2);
            assert_eq!(nodes[0].kind(), NodeKind::Element);
            assert_eq!(nodes[0].name(), Some("item"));
            assert_eq!(nodes[0].text(), Some("1"));
            assert_eq!(nodes[1].text(), Some("2"));
            assert_eq!(call.namespace_uri("my"), Some(EXT));
            assert!(call.namespace_uri("no-such-prefix").is_none());
            Ok(FnReturn::string("args-ok"))
        })
        .expect("register describe");
    style
        .register_function(EXT, "second", 0, 0, |call| {
            // Predicate context: the second of two items.
            let pos = call.context_position();
            let size = call.context_size();
            let ctx = call.context_node().expect("context node");
            assert_eq!(ctx.kind(), NodeKind::Element);
            assert_eq!(ctx.name(), Some("item"));
            assert_eq!(ctx.text(), Some("2"));
            assert!(call.current_node().is_some());
            Ok(FnReturn::boolean(pos == 2.0 && size == 2.0))
        })
        .expect("register second");
    let doc = parse(b"<r><item>1</item><item>2</item></r>");
    let out = style.apply_string(&doc).expect("apply");
    assert!(out.contains("args-ok|1"), "out: {out}");
}

#[test]
fn node_set_results_are_supported() {
    let xsl = sheet(
        "<xsl:template match=\"/\"><out><xsl:value-of select=\"count(my:first(//item))\"/>:\
         <xsl:value-of select=\"my:first(//item)\"/></out></xsl:template>",
    );
    let mut style = Stylesheet::compile(&xsl).expect("compile");
    style
        .register_function(EXT, "first", 1, 1, |call| {
            let nodes = call.arg_nodes(0);
            Ok(FnReturn::nodes(nodes.into_iter().take(1).collect()))
        })
        .expect("register first");
    let doc = parse(b"<r><item>a</item><item>b</item></r>");
    let out = style.apply_string(&doc).expect("apply");
    assert!(out.contains("1:a"), "out: {out}");
}

#[test]
fn imperative_return_helpers_and_fail() {
    let xsl = sheet(
        "<xsl:template match=\"/\"><out><xsl:value-of select=\"my:imp()\"/></out></xsl:template>",
    );
    let mut style = Stylesheet::compile(&xsl).expect("compile");
    style
        .register_function(EXT, "imp", 0, 0, |call| {
            call.return_number(7.0);
            Ok(FnReturn::Empty)
        })
        .expect("register imp");
    let doc = parse(b"<r/>");
    let out = style.apply_string(&doc).expect("apply");
    assert!(out.contains(">7<"), "out: {out}");

    // Imperative fail(): the recorded failure aborts the transform even
    // when the closure returns Ok.
    let mut failing = Stylesheet::compile(&sheet(
        "<xsl:template match=\"/\"><out><xsl:value-of select=\"my:fail()\"/></out></xsl:template>",
    ))
    .expect("compile");
    failing
        .register_function(EXT, "fail", 0, 0, |call| {
            call.fail("FOER0000", "imperative failure");
            Ok(FnReturn::Empty)
        })
        .expect("register fail");
    let res = failing.apply_string(&doc);
    assert!(
        matches!(res, Err(Error::Xpath)),
        "imperative fail must abort: {res:?}"
    );
}

#[test]
fn callback_error_aborts_the_transform() {
    let xsl = sheet(
        "<xsl:template match=\"/\"><out><xsl:value-of select=\"my:boom()\"/></out></xsl:template>",
    );
    let mut style = Stylesheet::compile(&xsl).expect("compile");
    style
        .register_function(EXT, "boom", 0, 0, |_call| {
            Err(FnError::new("FOER0000", "boom from rust"))
        })
        .expect("register boom");
    let doc = parse(b"<r/>");
    let res = style.apply_string(&doc);
    assert!(
        matches!(res, Err(Error::Xpath)),
        "callback error must abort: {res:?}"
    );
}

#[test]
fn panicking_callback_becomes_an_error_not_an_abort() {
    let xsl = sheet(
        "<xsl:template match=\"/\"><out><xsl:value-of select=\"my:panics()\"/></out></xsl:template>",
    );
    let mut style = Stylesheet::compile(&xsl).expect("compile");
    style
        .register_function(EXT, "panics", 0, 0, |_call| -> leptris::xslt::FnResult {
            panic!("kaboom")
        })
        .expect("register panics");
    let doc = parse(b"<r/>");
    let res = style.apply_string(&doc);
    assert!(
        matches!(res, Err(Error::Xpath)),
        "a panicking callback must fail the transform cleanly: {res:?}"
    );
}

#[test]
fn per_transform_state_is_fresh_for_each_apply_and_dropped() {
    struct Counter {
        n: u64,
        drops: Arc<AtomicUsize>,
    }
    impl Drop for Counter {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::SeqCst);
        }
    }

    let drops = Arc::new(AtomicUsize::new(0));
    let d = drops.clone();
    let xsl = sheet(
        "<xsl:template match=\"/\"><out><xsl:value-of select=\"my:next()\"/>-\
         <xsl:value-of select=\"my:next()\"/></out></xsl:template>",
    );
    let mut style = Stylesheet::compile(&xsl).expect("compile");
    style
        .register_function_with_state::<Counter, _, _>(
            EXT,
            "next",
            0,
            0,
            move || Counter {
                n: 0,
                drops: d.clone(),
            },
            |_call, st: &mut Counter| {
                st.n += 1;
                Ok(FnReturn::Number(st.n as f64))
            },
        )
        .expect("register next");
    let doc = parse(b"<r/>");
    let a = style.apply_string(&doc).expect("apply 1");
    assert!(a.contains(">1-2<"), "out: {a}");
    let b = style.apply_string(&doc).expect("apply 2");
    assert!(b.contains(">1-2<"), "state must reset per transform: {b}");
    assert_eq!(
        drops.load(Ordering::SeqCst),
        2,
        "each transform's state must be dropped when it ends"
    );
    drop(style);
    assert_eq!(drops.load(Ordering::SeqCst), 2);
}

#[test]
fn replace_unregister_and_function_available() {
    let xsl = sheet(
        "<xsl:template match=\"/\"><out><xsl:value-of select=\"my:f(2)\"/>|\
         <xsl:value-of select=\"function-available('my:f')\"/></out></xsl:template>",
    );
    let mut style = Stylesheet::compile(&xsl).expect("compile");
    style
        .register_function(EXT, "f", 1, 1, |call| {
            Ok(FnReturn::Number(call.arg_number(0).unwrap_or(0.0) * 2.0))
        })
        .expect("register f");
    let doc = parse(b"<r/>");
    let a = style.apply_string(&doc).expect("apply 1");
    assert!(a.contains("4|true"), "out: {a}");

    // Re-registration replaces in place.
    style
        .register_function(EXT, "f", 1, 1, |call| {
            Ok(FnReturn::Number(call.arg_number(0).unwrap_or(0.0) * 10.0))
        })
        .expect("re-register f");
    let b = style.apply_string(&doc).expect("apply 2");
    assert!(b.contains("20|true"), "out: {b}");

    style.unregister_function(EXT, "f").expect("unregister");
    assert!(
        matches!(style.unregister_function(EXT, "f"), Err(Error::NotFound)),
        "second unregister reports NotFound"
    );
    let res = style.apply_string(&doc);
    assert!(
        matches!(res, Err(Error::Xpath)),
        "unregistered function must fail the transform: {res:?}"
    );
}

#[test]
fn registration_validates_arity_and_names() {
    let mut style =
        Stylesheet::compile(&sheet("<xsl:template match=\"/\"><out/></xsl:template>"))
            .expect("compile");
    assert!(matches!(
        style.register_function(EXT, "f", 2, 1, |_| Ok(FnReturn::Empty)),
        Err(Error::InvalidArg)
    ));
    assert!(matches!(
        style.register_function(EXT, "", 0, 0, |_| Ok(FnReturn::Empty)),
        Err(Error::NullArg)
    ));
    assert!(matches!(
        style.unregister_function(EXT, "missing"),
        Err(Error::NotFound)
    ));
}

/* ---------------- schema-aware compile options ---------------- */

#[test]
fn schema_aware_inline_import_and_validate_source() {
    let xsl = format!(
        "<xsl:stylesheet {KXSL} xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
         exclude-result-prefixes=\"xs\" version=\"3.0\">\
         <xsl:import-schema><xs:schema><xs:element name=\"r\" type=\"xs:integer\"/></xs:schema></xsl:import-schema>\
         <xsl:template match=\"/\"><out><xsl:value-of select=\"count(/r)\"/></out></xsl:template></xsl:stylesheet>"
    );
    let style = Stylesheet::compile_with_options(xsl.as_bytes(), &CompileOptions::new())
        .expect("schema-aware compile");
    assert!(style.is_schema_aware());

    let valid = parse(b"<r>7</r>");
    style.validate_source(&valid).expect("valid source");
    style
        .validate_source_with_mode(&valid, ValidationMode::Lax)
        .expect("valid source (lax)");

    let invalid = parse(b"<r>not-an-integer</r>");
    assert!(
        matches!(style.validate_source(&invalid), Err(Error::Parse)),
        "invalid source must report Error::Parse"
    );

    let out = style.apply_string(&valid).expect("apply");
    assert!(out.contains("<out>1</out>"), "out: {out}");
}

#[test]
fn schema_resolver_receives_location_and_base_uri() {
    let seen: Arc<Mutex<Vec<(String, Option<String>)>>> = Arc::new(Mutex::new(Vec::new()));
    let seen2 = seen.clone();
    let xsd = b"<xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
                targetNamespace=\"urn:t\" xmlns:t=\"urn:t\" elementFormDefault=\"qualified\">\
                <xs:element name=\"doc\" type=\"xs:string\"/></xs:schema>"
        .to_vec();
    let resolver = move |location: &str, base_uri: Option<&str>| -> Option<Vec<u8>> {
        seen2
            .lock()
            .unwrap()
            .push((location.to_string(), base_uri.map(str::to_string)));
        Some(xsd.clone())
    };
    let opts = CompileOptions::new()
        .base_uri("file:///bundled/styles/main.xsl")
        .schema_resolver(&resolver);
    let xsl = "<xsl:stylesheet xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\" version=\"3.0\">\
               <xsl:import-schema namespace=\"urn:t\" schema-location=\"s/core.xsd\"/>\
               <xsl:template match=\"/\"><out/></xsl:template></xsl:stylesheet>";
    let style = Stylesheet::compile_with_options(xsl.as_bytes(), &opts).expect("compile");
    assert!(style.is_schema_aware());
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1, "resolver calls: {seen:?}");
        assert_eq!(seen[0].0, "s/core.xsd");
        assert_eq!(seen[0].1.as_deref(), Some("file:///bundled/styles/main.xsl"));
    }

    // A resolver returning None fails the compile (XTSE0215).
    let failing = |_location: &str, _base_uri: Option<&str>| -> Option<Vec<u8>> { None };
    let opts = CompileOptions::new().schema_resolver(&failing);
    assert!(matches!(
        Stylesheet::compile_with_options(xsl.as_bytes(), &opts),
        Err(Error::Xpath)
    ));

    // The XSD 1.1 dialect flag is accepted.
    let seen3: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let xsd2 = b"<xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
                 targetNamespace=\"urn:t\" xmlns:t=\"urn:t\" elementFormDefault=\"qualified\">\
                 <xs:element name=\"doc\" type=\"xs:string\"/></xs:schema>"
        .to_vec();
    let resolver2 = move |location: &str, _base: Option<&str>| -> Option<Vec<u8>> {
        seen3.lock().unwrap().push(location.to_string());
        Some(xsd2.clone())
    };
    let opts = CompileOptions::new().xsd11(true).schema_resolver(&resolver2);
    assert!(Stylesheet::compile_with_options(xsl.as_bytes(), &opts).is_ok());
}

#[test]
fn validate_source_without_imported_schema_is_not_supported() {
    let style =
        Stylesheet::compile(&sheet("<xsl:template match=\"/\"><out/></xsl:template>"))
            .expect("compile");
    assert!(!style.is_schema_aware());
    let doc = parse(b"<r/>");
    // LEPTRIS_ERROR_NOT_SUPPORTED (-9): the stylesheet imported no schema.
    assert!(matches!(
        style.validate_source(&doc),
        Err(Error::Unknown(-9))
    ));
}
