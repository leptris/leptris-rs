//! The validation faces (leptris-rs#151): XSD (`xsd::Schema`) and
//! Schematron (`schematron::Schema`) — compile once, validate many,
//! with the findings readable through owned Rust values.

use leptris::schematron::Schema as Schematron;
use leptris::xsd::Schema;
use leptris::{Document, Error};

const XSD: &[u8] = br#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema">
  <xs:element name="r"><xs:complexType><xs:sequence>
    <xs:element name="e" type="xs:integer"/>
  </xs:sequence></xs:complexType></xs:element>
</xs:schema>"#;

const SCHEMATRON: &[u8] = br#"<schema xmlns='http://purl.oclc.org/dsdl/schematron' queryBinding='xslt'>
  <pattern><rule context='item'><assert test='@v &lt;= 3'>v too big</assert></rule></pattern>
</schema>"#;

/* ---------------- XSD ---------------- */

#[test]
fn xsd_valid_instance_reports_no_violations() {
    let schema = Schema::compile(XSD).expect("compile");
    let doc = Document::parse(b"<r><e>7</e></r>").expect("parses");
    assert!(schema.validate(&doc).expect("validate").is_empty());
    assert!(schema.is_valid(&doc).expect("valid"));
}

#[test]
fn xsd_invalid_instance_enumerates_structured_violations() {
    let schema = Schema::compile(XSD).expect("compile");
    let doc = Document::parse(b"<r><e>x</e></r>").expect("parses");

    assert!(!schema.is_valid(&doc).expect("valid"));

    let violations = schema.validate(&doc).expect("validate");
    assert_eq!(violations.len(), 1);
    let v = &violations[0];
    assert_eq!(v.kind, "simpleType-facet");
    assert_eq!(v.component.as_deref(), Some("e"));
    assert_eq!((v.line, v.column), (1, 7));
    assert!(
        v.message.contains("lexical value does not match its type"),
        "message: {}",
        v.message
    );
}

#[test]
fn xsd_schema_reports_declaration_count_and_version() {
    let schema = Schema::compile(XSD).expect("compile");
    assert_eq!(schema.declaration_count(), 1);
    assert_eq!(schema.version(), "1.0");
    assert_eq!(schema.error(), None);

    // @version="1.1" flips the effective version (xs:alternative /
    // xs:assert semantics) without touching the compile face.
    let v11 = Schema::compile(
        br#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" version="1.1">
          <xs:element name="r" type="xs:string"/>
        </xs:schema>"#,
    )
    .expect("compile 1.1");
    assert_eq!(v11.version(), "1.1");
}

#[test]
fn xsd_broken_schema_is_an_error_not_a_degraded_handle() {
    // An unresolvable component makes the engine answer an
    // error-carrying handle with a non-OK status; the status is
    // authoritative, so compile refuses instead of handing back a
    // schema that validates nothing.
    let broken = Schema::compile(
        br#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema">
          <xs:element name="x"><xs:complexType><xs:sequence>
            <xs:element ref="nope"/>
          </xs:sequence></xs:complexType></xs:element>
        </xs:schema>"#,
    );
    assert!(matches!(broken, Err(Error::Parse)));

    // not an xs:schema document at all
    assert!(Schema::compile(b"<r/>").is_err());
    // empty input
    assert!(Schema::compile(b"").is_err());
}

#[test]
fn xsd_compiles_from_a_file_and_from_a_set() {
    let dir = std::env::temp_dir().join(format!("leptris-rs-151-xsd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let a = dir.join("set-a.xsd");
    let b = dir.join("set-b.xsd");
    std::fs::write(
        &a,
        br#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"
             targetNamespace="urn:a" xmlns="urn:a">
          <xs:element name="ea" type="xs:string"/>
        </xs:schema>"#,
    )
    .expect("write a");
    std::fs::write(
        &b,
        br#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"
             targetNamespace="urn:b" xmlns:b="urn:b" xmlns:a="urn:a">
          <xs:import namespace="urn:a" schemaLocation="set-a.xsd"/>
          <xs:element name="eb"><xs:complexType><xs:sequence>
            <xs:element ref="a:ea"/>
          </xs:sequence></xs:complexType></xs:element>
        </xs:schema>"#,
    )
    .expect("write b");

    // A SET compile merges both documents: the head's content model
    // can see the imported document's declarations.
    let set = Schema::compile_set(&[b.to_str().unwrap(), a.to_str().unwrap()])
        .expect("set compile");
    let good = Document::parse(
        b"<b:eb xmlns:b='urn:b' xmlns:a='urn:a'><a:ea>x</a:ea></b:eb>",
    )
    .expect("parses");
    assert!(set.is_valid(&good).expect("valid"));

    // The single-file face resolves the same relative schemaLocation.
    let single = Schema::compile_file(b.to_str().unwrap()).expect("file compile");
    assert!(single.is_valid(&good).expect("valid"));

    // An unreadable path is an IO/parse error, never a panic.
    assert!(Schema::compile_file(dir.join("absent.xsd").to_str().unwrap()).is_err());
    // An empty set is refused before the engine runs.
    assert!(matches!(
        Schema::compile_set(&[]),
        Err(Error::InvalidArg)
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

/* ------------- Schematron ------------- */

#[test]
fn schematron_valid_and_invalid_verdicts() {
    let sch = Schematron::compile(SCHEMATRON, None).expect("compile");
    let good = Document::parse(b"<r><item v='2'/></r>").expect("parses");
    let bad = Document::parse(b"<r><item v='9'/></r>").expect("parses");
    assert!(sch.is_valid(&good));
    assert!(!sch.is_valid(&bad));
}

#[test]
fn schematron_validate_returns_a_queryable_svrl_document() {
    let sch = Schematron::compile(SCHEMATRON, None).expect("compile");
    let doc = Document::parse(b"<r><item v='9'/></r>").expect("parses");
    let svrl = sch.validate(&doc).expect("svrl report");

    // The report is an ordinary Document: query it with XPath.
    let count = |expr: &str| svrl.xpath(expr).expect("xpath").number();
    assert_eq!(count("count(//*[local-name()='schematron-output'])"), 1.0);
    assert_eq!(count("count(//*[local-name()='failed-assert'])"), 1.0);

    let text = svrl
        .xpath("string((//*[local-name()='failed-assert'])[1]/*[local-name()='text'])")
        .expect("xpath")
        .to_string();
    assert!(text.contains("v too big"), "svrl text: {text}");

    let location = svrl
        .xpath("string((//*[local-name()='failed-assert'])[1]/@location)")
        .expect("xpath")
        .to_string();
    assert_eq!(location, "/r/item");
}

#[test]
fn schematron_reports_do_not_invalidate() {
    let sch = Schematron::compile(
        br#"<schema xmlns='http://purl.oclc.org/dsdl/schematron' queryBinding='xslt'>
          <pattern><rule context='item'><report test='@v'>has v</report></rule></pattern>
        </schema>"#,
        None,
    )
    .expect("compile");
    let doc = Document::parse(b"<r><item v='9'/></r>").expect("parses");
    assert!(sch.is_valid(&doc));
    let svrl = sch.validate(&doc).expect("svrl");
    assert_eq!(
        svrl
            .xpath("count(//*[local-name()='successful-report'])")
            .expect("xpath")
            .number(),
        1.0
    );
}

#[test]
fn schematron_phase_selects_the_active_patterns() {
    let sch = Schematron::compile(
        br#"<schema xmlns='http://purl.oclc.org/dsdl/schematron' queryBinding='xslt'>
          <phase id='quick'><active pattern='p1'/></phase>
          <pattern id='p1'><rule context='a'><assert test='@v'>a needs v</assert></rule></pattern>
          <pattern id='p2'><rule context='b'><assert test='@w'>b needs w</assert></rule></pattern>
        </schema>"#,
        Some("quick"),
    )
    .expect("compile");
    let svrl = sch
        .validate(&Document::parse(b"<r><a/><b/></r>").expect("parses"))
        .expect("svrl");
    assert_eq!(
        svrl
            .xpath("count(//*[local-name()='failed-assert'])")
            .expect("xpath")
            .number(),
        1.0,
        "only the phase's pattern runs"
    );
    let text = svrl
        .xpath("string((//*[local-name()='failed-assert'])[1]/*[local-name()='text'])")
        .expect("xpath")
        .to_string();
    assert!(text.contains("a needs v"), "svrl text: {text}");

    // No phase: every pattern runs.
    let all = Schematron::compile(
        br#"<schema xmlns='http://purl.oclc.org/dsdl/schematron' queryBinding='xslt'>
          <phase id='quick'><active pattern='p1'/></phase>
          <pattern id='p1'><rule context='a'><assert test='@v'>a needs v</assert></rule></pattern>
          <pattern id='p2'><rule context='b'><assert test='@w'>b needs w</assert></rule></pattern>
        </schema>"#,
        None,
    )
    .expect("compile");
    let svrl = all
        .validate(&Document::parse(b"<r><a/><b/></r>").expect("parses"))
        .expect("svrl");
    assert_eq!(
        svrl
            .xpath("count(//*[local-name()='failed-assert'])")
            .expect("xpath")
            .number(),
        2.0
    );
}

#[test]
fn schematron_unsupported_query_binding_fails_the_compile() {
    // The engine accepts queryBinding='xslt' only; anything else is a
    // schema-level error, surfaced through the status channel.
    let broken = Schematron::compile(
        br#"<schema xmlns='http://purl.oclc.org/dsdl/schematron' queryBinding='xpath2'>
          <pattern><rule context='/'><assert test='true()'/></rule></pattern>
        </schema>"#,
        None,
    );
    assert!(matches!(broken, Err(Error::Parse)));
}

#[test]
fn schematron_compiles_from_a_file_with_and_without_a_phase() {
    let path = std::env::temp_dir().join(format!(
        "leptris-rs-151-sch-{}.xml",
        std::process::id()
    ));
    std::fs::write(&path, SCHEMATRON).expect("write schema");
    let path = path.to_str().unwrap().to_string();

    let sch = Schematron::compile_file(&path, None).expect("file compile");
    assert!(!sch.is_valid(&Document::parse(b"<r><item v='9'/></r>").expect("parses")));

    // The phase entry reads the same file and rides parse_phase: the
    // 'quick' phase activates p1 only, so p2's assert never runs.
    let phased_schema = br#"<schema xmlns='http://purl.oclc.org/dsdl/schematron' queryBinding='xslt'>
          <phase id='quick'><active pattern='p1'/></phase>
          <pattern id='p1'><rule context='a'><assert test='@v'>a needs v</assert></rule></pattern>
          <pattern id='p2'><rule context='b'><assert test='@w'>b needs w</assert></rule></pattern>
        </schema>"#;
    let phased_path = std::env::temp_dir().join(format!(
        "leptris-rs-151-sch-phase-{}.xml",
        std::process::id()
    ));
    std::fs::write(&phased_path, phased_schema).expect("write phased schema");
    let phased_path = phased_path.to_str().unwrap().to_string();

    let doc = Document::parse(b"<r><a/><b/></r>").expect("parses");
    let phased = Schematron::compile_file(&phased_path, Some("quick"))
        .expect("file compile with phase");
    assert_eq!(
        phased
            .validate(&doc)
            .expect("svrl")
            .xpath("count(//*[local-name()='failed-assert'])")
            .expect("xpath")
            .number(),
        1.0
    );
    // Without the phase, both patterns run.
    let unphased = Schematron::compile_file(&phased_path, None).expect("file compile");
    assert_eq!(
        unphased
            .validate(&doc)
            .expect("svrl")
            .xpath("count(//*[local-name()='failed-assert'])")
            .expect("xpath")
            .number(),
        2.0
    );

    assert!(Schematron::compile_file("/nonexistent/leptris-151.sch", None).is_err());
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_file(phased_path);
}
