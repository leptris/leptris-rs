//! Shared wasm-face test bodies (#1900). Included by the node and
//! browser test binaries via a macro so both runners exercise the
//! identical set.

#[macro_export]
macro_rules! wasm_face_tests {
    () => {
        #[wasm_bindgen_test]
        fn parse_xpath_roundtrip() {
            let doc = leptris::wasmface::WasmDocument::parse(
                "<root><item id=\"1\">alpha</item>\
                 <item id=\"2\">beta</item></root>",
            )
            .expect("parse");
            assert_eq!(doc.root_name().as_deref(), Some("root"));
            assert_eq!(doc.xpath_count("//item").unwrap(), 2);
            assert_eq!(doc.xpath("//item[1]").unwrap(), "alpha");
            assert_eq!(doc.xpath("count(//item)").unwrap(), "2");
            assert_eq!(doc.xpath("1+1").unwrap(), "2");
        }

        #[wasm_bindgen_test]
        fn serialize_roundtrip_keeps_attributes() {
            let doc = leptris::wasmface::WasmDocument::parse(
                "<w:document xmlns:w=\"u\"><w:r><w:sz w:val=\"24\"/></w:r>\
                 </w:document>",
            )
            .expect("parse");
            let xml = doc.to_xml().unwrap();
            assert!(xml.contains("<w:sz w:val=\"24\"/>"), "xml: {xml}");
        }

        #[wasm_bindgen_test]
        fn parse_error_surfaces_status() {
            assert!(leptris::wasmface::WasmDocument::parse("<r>").is_err());
        }

        #[wasm_bindgen_test]
        fn node_handles_walk_and_write() {
            let doc =
                leptris::wasmface::WasmDocument::parse("<root><a x='1'>t1</a><b/></root>").unwrap();
            let root = doc.root().expect("root");
            assert_eq!(root.name().as_deref(), Some("root"));
            let kids = root.children();
            assert_eq!(kids.len(), 2, "a + b in document order");
            assert_eq!(kids[0].name().as_deref(), Some("a"));
            assert_eq!(kids[0].text().as_deref(), Some("t1"));
            assert_eq!(kids[0].kind(), leptris::wasmface::WasmNodeKind::Element);

            // write face: build a document from scratch and serialize
            let built = leptris::wasmface::WasmDocument::parse("<w/>").unwrap();
            let top = built.root().expect("w");
            let child = built.create_element("kid").expect("kid");
            child.set_attribute("k", "v").expect("set attr");
            top.add_child(child).expect("attach");
            let text = built.create_text("hello").expect("text");
            top.add_child(text).expect("attach text");
            let xml = built.to_xml().unwrap();
            assert!(xml.contains("<kid k=\"v\"/>"), "xml: {xml}");
            assert!(xml.contains("hello"), "xml: {xml}");

            // xpath nodeset over handles (NODESET=0, NUMBER=2, BOOLEAN=1)
            let res = doc.xpath_full("//a").unwrap();
            assert_eq!(res.kind(), 0, "nodeset");
            assert_eq!(res.nodes().len(), 1);
            assert_eq!(res.nodes()[0].name().as_deref(), Some("a"));
            let count = doc.xpath_full("count(//*)").unwrap();
            assert_eq!(count.kind(), 2, "number");
            assert!((count.number() - 3.0).abs() < 1e-9);
            let flag = doc.xpath_full("count(//a) = 1").unwrap();
            assert_eq!(flag.kind(), 1, "boolean");
            assert!(flag.boolean());
        }

        #[wasm_bindgen_test]
        fn xsd_validate_roundtrip() {
            let schema = leptris::wasmface::compile_xsd(
                "<xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\">\
                 <xs:element name=\"r\"><xs:complexType><xs:sequence>\
                 <xs:element name=\"e\" type=\"xs:string\"/></xs:sequence>\
                 </xs:complexType></xs:element></xs:schema>",
            )
            .expect("compile");
            let good = leptris::wasmface::WasmDocument::parse("<r><e>x</e></r>").unwrap();
            assert!(schema.validate_doc(&good).unwrap(), "valid instance");

            let bad = leptris::wasmface::WasmDocument::parse("<r><e>x</e><e>y</e></r>").unwrap();
            assert!(!schema.validate_doc(&bad).unwrap(), "invalid instance");
            let rows = schema.last_errors();
            assert!(!rows.is_empty(), "error rows must enumerate");
        }

        #[wasm_bindgen_test]
        fn namespace_reads() {
            let doc = leptris::wasmface::WasmDocument::parse(
                "<root xmlns:ns=\"urn:n\"><ns:child>t</ns:child><plain/></root>",
            )
            .unwrap();
            let root = doc.root().expect("root");
            assert!(root.namespace_uri().is_none(), "no-ns root");
            let kids = root.children();
            assert_eq!(kids[0].namespace_uri().as_deref(), Some("urn:n"));
            assert_eq!(kids[0].prefix().as_deref(), Some("ns"));
            assert_eq!(kids[1].namespace_uri(), None);
            assert_eq!(kids[1].prefix(), None);
        }

        #[wasm_bindgen_test]
        fn attribute_pairs_lanes() {
            let doc = leptris::wasmface::WasmDocument::parse(
                "<root a=\"1\" ns:b=\"2\" xmlns:ns=\"urn:n\"/>",
            )
            .unwrap();
            let pairs = doc.root().expect("root").attribute_pairs().expect("pairs");
            assert_eq!(pairs.len(), 2);
            assert_eq!(pairs[0].name(), "a");
            assert_eq!(pairs[0].value(), "1");
            assert_eq!(pairs[0].uri(), None, "no-namespace attr has no uri lane");
            // engine-qualified name; prefix/uri lanes carry the split
            assert_eq!(pairs[1].name(), "ns:b");
            assert_eq!(pairs[1].prefix().as_deref(), Some("ns"));
            assert_eq!(pairs[1].uri().as_deref(), Some("urn:n"));
        }

        #[wasm_bindgen_test]
        fn attribute_pairs_no_ns_after_namespaced() {
            // A no-namespace attribute AFTER a namespaced one used to
            // slice a lane to SIZE_MAX and trap (wasm `unreachable`).
            for xml in [
                "<a xmlns:p=\"urn:p\" p:x=\"1\" y=\"2\"/>",
                "<a y=\"2\" xmlns:p=\"urn:p\" p:x=\"1\"/>",
            ] {
                let doc = leptris::wasmface::WasmDocument::parse(xml).unwrap();
                let pairs = doc.root().expect("root").attribute_pairs().expect("pairs");
                let x = pairs.iter().find(|a| a.name() == "p:x").expect("p:x");
                let y = pairs.iter().find(|a| a.name() == "y").expect("y");
                assert_eq!(x.value(), "1", "{xml}");
                assert_eq!(x.prefix().as_deref(), Some("p"), "{xml}");
                assert_eq!(x.uri().as_deref(), Some("urn:p"), "{xml}");
                assert_eq!(y.value(), "2", "{xml}");
                assert_eq!(y.prefix(), None, "{xml}");
                assert_eq!(y.uri(), None, "{xml}");
            }
        }

        #[wasm_bindgen_test]
        fn attribute_pairs_mixed_three() {
            let doc = leptris::wasmface::WasmDocument::parse(
                "<a xmlns:p=\"urn:p\" xmlns:q=\"urn:q\" p:x=\"1\" y=\"2\" q:z=\"3\"/>",
            )
            .unwrap();
            let pairs = doc.root().expect("root").attribute_pairs().expect("pairs");
            let got: Vec<_> = pairs
                .iter()
                .filter(|a| !a.name().starts_with("xmlns"))
                .map(|a| (a.name(), a.value(), a.prefix(), a.uri()))
                .collect();
            let s = |v: &str| Some(v.to_string());
            assert_eq!(
                got,
                vec![
                    ("p:x".to_string(), "1".to_string(), s("p"), s("urn:p")),
                    ("y".to_string(), "2".to_string(), None, None),
                    ("q:z".to_string(), "3".to_string(), s("q"), s("urn:q")),
                ]
            );
        }

        #[wasm_bindgen_test]
        fn capabilities_describe_engine() {
            let caps = leptris::wasmface::engine_capabilities();
            assert!(caps.caps() > 0.0, "engine advertises bits");
            assert_eq!(caps.descriptor_version(), 1);
            assert!(caps.serves(1.0), "bit 0 must be served by any engine");
        }

        #[wasm_bindgen_test]
        fn parse_html_whatwg() {
            let doc = leptris::wasmface::parse_html("<p>hello<br>world</p>").unwrap();
            let xml = doc.to_xml().unwrap();
            assert!(xml.to_lowercase().contains("hello"), "text kept: {xml}");
            assert!(doc.root_name().is_some());
        }

        #[wasm_bindgen_test]
        fn schema_set_through_vfs() {
            const A: &str = "<xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
                 targetNamespace=\"urn:a\" xmlns=\"urn:a\">\
                 <xs:element name=\"ea\" type=\"xs:string\"/></xs:schema>";
            const B: &str = "<xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" \
                 targetNamespace=\"urn:b\" xmlns:b=\"urn:b\" xmlns:a=\"urn:a\">\
                 <xs:import namespace=\"urn:a\" schemaLocation=\"set-a.xsd\"/>\
                 <xs:element name=\"eb\"><xs:complexType><xs:sequence>\
                 <xs:element ref=\"a:ea\"/></xs:sequence></xs:complexType>\
                 </xs:element></xs:schema>";
            leptris::wasmface::register_file(
                "/virtual/set-a.xsd".to_string(),
                A.as_bytes().to_vec(),
            )
            .expect("register a");
            leptris::wasmface::register_file(
                "/virtual/set-b.xsd".to_string(),
                B.as_bytes().to_vec(),
            )
            .expect("register b");
            let schema = leptris::wasmface::compile_xsd_set(vec![
                "/virtual/set-b.xsd".to_string(),
                "/virtual/set-a.xsd".to_string(),
            ])
            .expect("set compile through vfs");
            let good = leptris::wasmface::WasmDocument::parse(
                "<b:eb xmlns:b=\"urn:b\" xmlns:a=\"urn:a\"><a:ea>x</a:ea></b:eb>",
            )
            .unwrap();
            assert!(
                schema.validate_doc(&good).unwrap(),
                "imported set validates"
            );
        }

        #[wasm_bindgen_test]
        fn loud_failures() {
            // unregistered path: the face refuses before the engine runs
            assert!(
                leptris::wasmface::compile_xsd_set(vec!["/virtual/nope.xsd".to_string()]).is_err(),
                "unregistered path must fail"
            );
            // broken schema: error-carrying-handle contract — status is
            // authoritative, so compile raises instead of returning a
            // degraded schema
            assert!(leptris::wasmface::compile_xsd(
                "<xs:schema xmlns:xs=\"http://www.w3.org/2001/XMLSchema\">\
                 <xs:element name=\"x\"><xs:complexType><xs:sequence>\
                 <xs:element ref=\"nope\"/></xs:sequence></xs:complexType>\
                 </xs:element></xs:schema>",
            )
            .is_err());
        }

        #[wasm_bindgen_test]
        fn attribute_single_read() {
            let doc = leptris::wasmface::WasmDocument::parse(
                "<root id=\"r1\" w:val=\"7\" xmlns:w=\"u\"/>",
            )
            .expect("parse");
            let root = doc.root().expect("root");
            assert_eq!(root.attribute("id").as_deref(), Some("r1"));
            assert_eq!(root.attribute("w:val").as_deref(), Some("7"));
            assert_eq!(root.attribute("absent"), None);
        }

        #[wasm_bindgen_test]
        fn element_rows_preorder_batches_and_resume() {
            let doc =
                leptris::wasmface::WasmDocument::parse("<a id=\"top\"><b><c/></b><d>text</d></a>")
                    .expect("parse");
            let root = doc.root().expect("root");
            // whole subtree in one budget
            let all = root.element_rows(0, 10).expect("batch");
            assert!(all.is_done());
            assert_eq!(all.rows().len(), 4); // a, b, c, d
            assert_eq!(all.rows()[0].name(), "a");
            assert_eq!(all.rows()[0].depth(), 0);
            assert_eq!(all.rows()[0].attrs().len(), 1);
            assert_eq!(all.rows()[0].attrs()[0].name(), "id");
            assert_eq!(all.rows()[3].name(), "d");
            assert_eq!(all.rows()[3].text(), "text");
            // budgeted: first batch of 2, resume, exhaust
            let b1 = root.element_rows(0, 2).expect("b1");
            assert_eq!(b1.rows().len(), 2);
            assert!(!b1.is_done());
            assert_eq!(b1.next_cursor(), 2);
            let b2 = root.element_rows(b1.next_cursor(), 2).expect("b2");
            assert_eq!(b2.rows().len(), 2);
            assert!(b2.is_done());
            // a cursor past the end is an empty done batch
            let b3 = root.element_rows(99, 2).expect("b3");
            assert!(b3.rows().is_empty());
            assert!(b3.is_done());
        }

        #[wasm_bindgen_test]
        fn create_comment_cdata_pi_and_add_child() {
            use leptris::wasmface::{WasmDocument, WasmNodeKind};
            let doc = WasmDocument::parse("<r/>").unwrap();
            let root = doc.root().expect("root");
            let c = root
                .add_child(doc.create_comment(" note ").unwrap())
                .unwrap();
            let d = root.add_child(doc.create_cdata("a<b&c").unwrap()).unwrap();
            let p = root
                .add_child(doc.create_pi("xml-stylesheet", "href=\"s.css\"").unwrap())
                .unwrap();
            assert_eq!(c.kind(), WasmNodeKind::Comment);
            assert_eq!(d.kind(), WasmNodeKind::Cdata);
            assert_eq!(p.kind(), WasmNodeKind::Pi);
            assert_eq!(root.children().len(), 3);
            let xml = doc.to_xml().unwrap();
            assert!(xml.contains("<!-- note -->"), "xml: {xml}");
            assert!(xml.contains("<![CDATA[a<b&c]]>"), "xml: {xml}");
            assert!(
                xml.contains("<?xml-stylesheet href=\"s.css\"?>"),
                "xml: {xml}"
            );
        }

        #[wasm_bindgen_test]
        fn remove_attribute_reports_presence() {
            let doc = leptris::wasmface::WasmDocument::parse(
                "<r a=\"1\" b=\"2\" xmlns:n=\"urn:n\" n:c=\"3\"/>",
            )
            .unwrap();
            let root = doc.root().expect("root");
            assert!(root.remove_attribute("a").unwrap());
            assert!(!root.remove_attribute("a").unwrap(), "already gone");
            assert!(!root.remove_attribute("nope").unwrap());
            assert!(root.remove_attribute("n:c").unwrap(), "spelled name");
            let names: Vec<String> = root
                .attribute_pairs()
                .unwrap()
                .iter()
                .map(|a| a.name())
                .collect();
            assert_eq!(names, vec!["b".to_string()]);
            let xml = doc.to_xml().unwrap();
            assert!(
                !xml.contains("a=\"1\"") && !xml.contains("n:c"),
                "xml: {xml}"
            );
        }

        #[wasm_bindgen_test]
        fn parse_error_carries_position() {
            use leptris::wasmface::{last_parse_error, WasmDocument};
            assert!(WasmDocument::parse("<r>\n <a>\n  </b></r>").is_err());
            let e = last_parse_error().expect("engine recorded the failure");
            assert_eq!((e.line(), e.column()), (3, 7), "{}", e.message());
            assert!(e.message().contains("mismatch"), "{}", e.message());
        }

        #[wasm_bindgen_test]
        fn parse_with_options_applies_max_depth() {
            use leptris::wasmface::{WasmDocument, WasmParseOptions};
            let deep = format!("{}{}", "<a>".repeat(20), "</a>".repeat(20));
            assert!(WasmDocument::parse(&deep).is_ok());
            let mut opts = WasmParseOptions::new();
            opts.max_depth = 5;
            assert!(WasmDocument::parse_with_options(&deep, &opts).is_err());
            opts.max_depth = 0;
            let doc = WasmDocument::parse_with_options("<r><x/></r>", &opts).unwrap();
            assert_eq!(doc.xpath_count("//x").unwrap(), 1);
        }

        #[wasm_bindgen_test]
        fn node_xpath_uses_the_element_as_context() {
            let doc = leptris::wasmface::WasmDocument::parse(
                "<r xmlns:n=\"urn:n\"><n:a x=\"1\"/><n:a x=\"2\"/><b/></r>",
            )
            .unwrap();
            let kids = doc.root().expect("root").children();
            assert_eq!(kids[1].xpath("string(@x)").unwrap(), "2");
            assert_eq!(kids[1].xpath("namespace-uri(.)").unwrap(), "urn:n");
            assert_eq!(kids[2].xpath("name(.)").unwrap(), "b");
        }

        /// Conformance dataset rows (moxml schema 5): charref
        /// whitespace in attribute values round-trips re-escaped, and
        /// c14n is byte-identical to the native build. Both regressed
        /// when the shim's *printf returned 0 — the engine's
        /// `out += sprintf(...)` emitters never advanced, so the next
        /// write ate the escape. Native-only tests cannot catch this:
        /// the shim only compiles under wasm32.
        #[wasm_bindgen_test]
        fn serialize_options_keep_attr_charref_whitespace() {
            let out =
                leptris::wasmface::serialize_with_options(r#"<r a="x&#10;y"/>"#, 0, true).unwrap();
            assert_eq!(out, r#"<r a="x&#10;y"></r>"#, "serialize: {out}");
        }

        #[wasm_bindgen_test]
        fn c14n_matches_the_native_bytes() {
            let canonical =
                leptris::wasmface::c14n_canonicalize(r#"<r a="1" b="2"><x>  t </x></r>"#, false)
                    .unwrap();
            assert_eq!(canonical, r#"<r a="1" b="2"><x>  t </x></r>"#);
        }

        #[wasm_bindgen_test]
        fn xslt_compile_apply_params_and_result_doc() {
            use leptris::wasmface::{compile_xslt, WasmStylesheet};
            let xsl = "<xsl:stylesheet xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\" \
                version=\"1.0\"><xsl:output omit-xml-declaration=\"yes\"/>\
                <xsl:param name=\"label\" select=\"'default'\"/>\
                <xsl:template match=\"/\"><out label=\"{$label}\">\
                <xsl:value-of select=\"count(//item)\"/></out></xsl:template>\
                </xsl:stylesheet>";
            let sheet: WasmStylesheet = compile_xslt(xsl).unwrap();
            assert_eq!(
                sheet.apply_string("<r><item/><item/></r>").unwrap(),
                "<out label=\"default\">2</out>"
            );
            let params = js_sys::Object::new();
            js_sys::Reflect::set(
                &params,
                &wasm_bindgen::JsValue::from("label"),
                &wasm_bindgen::JsValue::from("X"),
            )
            .unwrap();
            assert_eq!(
                sheet
                    .apply_string_with_params("<r><item/></r>", params.clone())
                    .unwrap(),
                "<out label=\"X\">1</out>"
            );
            let doc = sheet
                .apply_to_with_params("<r><item/></r>", params)
                .unwrap();
            assert_eq!(doc.root_name().as_deref(), Some("out"));
            assert_eq!(doc.root().unwrap().xpath("string(@label)").unwrap(), "X");
            assert_eq!(doc.to_xml().unwrap(), "<out label=\"X\">1</out>");
            assert!(compile_xslt("<xsl:stylesheet").is_err());
        }

        #[wasm_bindgen_test]
        fn xslt_extension_functions_select_predicate_avt() {
            use leptris::wasmface::compile_xslt;
            let xsl = "<xsl:stylesheet xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\" \
                xmlns:my=\"urn:test\" version=\"1.0\">\
                <xsl:template match=\"/\"><out a=\"{my:shout('avt')}\">\
                <xsl:value-of select=\"my:shout('hi')\"/>\
                <xsl:if test=\"my:shout('yes') = 'YES'\">!</xsl:if>\
                </out></xsl:template></xsl:stylesheet>";
            let mut sheet = compile_xslt(xsl).unwrap();
            let upper =
                js_sys::Function::new_with_args("args", "return args[0].toUpperCase()");
            sheet
                .register_function("urn:test".into(), "shout".into(), 1, 1, upper)
                .unwrap();
            let out = sheet.apply_string("<r/>").unwrap();
            assert!(out.contains("a=\"AVT\""), "avt: {out}");
            assert!(out.contains("HI"), "value-of: {out}");
            assert!(out.contains("!"), "if: {out}");
            sheet
                .unregister_function("urn:test".into(), "shout".into())
                .unwrap();
            assert!(
                sheet.apply_string("<r/>").is_err(),
                "an unregistered extension function fails the transform"
            );
            let boom =
                js_sys::Function::new_with_args("args", "throw new Error('boom')");
            sheet
                .register_function("urn:test".into(), "shout".into(), 1, 1, boom)
                .unwrap();
            assert!(
                sheet.apply_string("<r/>").is_err(),
                "a throwing callback fails the transform"
            );
        }

        #[wasm_bindgen_test]
        fn xslt_streaming_result_and_sink() {
            use leptris::wasmface::{compile_xslt, WasmXsltStreamOptions};
            use wasm_bindgen::JsCast;
            let xsl = "<xsl:stylesheet xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\" \
                version=\"3.0\"><xsl:output omit-xml-declaration=\"yes\"/>\
                <xsl:mode streamable=\"yes\"/>\
                <xsl:template match=\"item\">\
                <row id=\"{@id}\"><xsl:value-of select=\"name\"/></row>\
                </xsl:template>\
                <xsl:template match=\"/\"><out>\
                <xsl:apply-templates select=\"r/item\"/></out></xsl:template>\
                </xsl:stylesheet>";
            let sheet = compile_xslt(xsl).unwrap();
            sheet.check_streamable().unwrap();
            let xml = "<r><item id=\"a\"><name>x</name></item>\
                       <item id=\"b\"><name>y</name></item></r>";
            let expected =
                "<out><row id=\"a\">x</row><row id=\"b\">y</row></out>";
            assert_eq!(sheet.apply_stream(xml).unwrap(), expected);
            let mut opts = WasmXsltStreamOptions::new();
            opts.require_streamable = true;
            assert_eq!(
                sheet.apply_stream_with_options(xml, &opts).unwrap(),
                expected
            );
            let chunks = std::rc::Rc::new(std::cell::RefCell::new(Vec::<u8>::new()));
            let sink_buf = chunks.clone();
            let closure: wasm_bindgen::closure::Closure<
                dyn FnMut(js_sys::Uint8Array),
            > = wasm_bindgen::closure::Closure::wrap(Box::new(
                move |chunk: js_sys::Uint8Array| {
                    let mut buf = vec![0u8; chunk.length() as usize];
                    chunk.copy_to(&mut buf);
                    sink_buf.borrow_mut().extend_from_slice(&buf);
                },
            ));
            let sink: js_sys::Function = closure
                .as_ref()
                .unchecked_ref::<js_sys::Function>()
                .clone();
            sheet.apply_stream_to_sink(xml, &opts, sink).unwrap();
            drop(closure);
            let got = String::from_utf8(chunks.borrow().clone()).unwrap();
            assert_eq!(got, expected);
        }

        #[wasm_bindgen_test]
        fn xslt_schema_aware_compile_and_validate() {
            use leptris::wasmface::{
                compile_xslt, compile_xslt_with_options, WasmXsltCompileOptions,
            };
            let xsl = "<xsl:stylesheet xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\" \
                xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" exclude-result-prefixes=\"xs\" \
                version=\"3.0\"><xsl:output omit-xml-declaration=\"yes\"/>\
                <xsl:import-schema><xs:schema>\
                <xs:element name=\"doc\"><xs:complexType><xs:sequence>\
                <xs:element name=\"n\" type=\"xs:integer\"/>\
                </xs:sequence></xs:complexType></xs:element>\
                <xs:element name=\"n\" type=\"xs:integer\"/>\
                </xs:schema></xsl:import-schema>\
                <xsl:template match=\"/\"><out>\
                <xsl:value-of select=\"data(/doc/n) instance of xs:integer\"/>\
                <xsl:value-of select=\"data(/doc/n) + 1\"/>\
                </out></xsl:template></xsl:stylesheet>";
            let sheet =
                compile_xslt_with_options(xsl, &WasmXsltCompileOptions::new()).unwrap();
            assert!(sheet.is_schema_aware());
            assert_eq!(
                sheet.apply_string("<doc><n>7</n></doc>").unwrap(),
                "<out>true8</out>"
            );
            assert!(sheet.validate_source("<doc><n>7</n></doc>").is_ok());
            assert!(sheet.validate_source("<doc><n>oops</n></doc>").is_err());
            let plain = compile_xslt(
                "<xsl:stylesheet xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\" \
                 version=\"1.0\"><xsl:template match=\"/\"><out/></xsl:template>\
                 </xsl:stylesheet>",
            )
            .unwrap();
            assert!(!plain.is_schema_aware());
            assert!(plain.validate_source("<a/>").is_err());
        }
    };
}
