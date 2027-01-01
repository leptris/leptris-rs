//! Streaming / incremental XML writer (leptris-rs#215).
//!
//! Byte-identity against the crate's DOM serialization face
//! (`serialize`, `serialize_with`, `serialize_with_options`), the
//! option surface (declaration, DOCTYPE, line endings, indent unit,
//! expand-empty), the error contract, and a throughput comparison.

use std::io;
use std::time::Instant;

use leptris::{
    serialize_with, serialize_with_options, Document, Element, Error, HtmlMethod, Node, NodeKind,
    Result, SerializeOptions, XmlWriter, XmlWriterOptions,
};

const DOCS: &[&str] = &[
    "<root><a id=\"1\" b=\"x&amp;y\">hello &lt;&gt; &amp; world</a><b/><c/></root>",
    "<p:root xmlns:p=\"urn:p\" xmlns=\"urn:def\" p:attr=\"v\" id=\"r\">\
     <child p:attr=\"v\">text</child><empty/></p:root>",
    "<root><p>Hello <b>bold</b> and <i>it</i>!</p><q>plain</q></root>",
    "<root><a x=\"a&#9;b&#10;c&#13;d&quot;e&apos;f&lt;g&gt;h&amp;i\">t</a></root>",
    "<root>\n  <a>one</a>\n  <!-- note -->\n  <?pi data?>\n  <b/>\n  <?pi2?>\n</root>",
    "<root><a><![CDATA[x < y & z]]></a>\
     <b><![CDATA[a]]]]><![CDATA[>b]]></b><c><![CDATA[]]></c></root>",
    "<root><a>  </a><b> x </b></root>",
    "<root><p>lead <b>bold</b><i>tail</i> end</p></root>",
    "<root><a><b><c><d>deep</d></c></b></a></root>",
    "<doc xmlns=\"urn:default\"><item/><item>v</item></doc>",
];

fn blank_line(s: &str) -> bool {
    s.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
}

/// Replay an element subtree through the streaming writer with the DOM
/// serializer's layout decisions (mixed content declared up front).
fn write_element<W: io::Write>(
    w: &mut XmlWriter<W>,
    el: &Element<'_>,
    parent_mixed: bool,
) -> Result<()> {
    let kids: Vec<Node> = el.child_nodes().collect();
    let has_text = kids.iter().any(|n| match n.kind() {
        NodeKind::CData => true,
        NodeKind::Text => n.text().map_or(false, |t| !blank_line(t)),
        _ => false,
    });
    let mixed = parent_mixed || has_text;
    let prefix = el.prefix().filter(|p| !p.is_empty());
    if mixed {
        w.start_element_mixed(prefix, el.name())?;
    } else {
        w.start_element(prefix, el.name())?;
    }
    for ns in el.namespace_declarations() {
        let p = ns.prefix.filter(|s| !s.is_empty());
        w.ns_decl(p, ns.uri)?;
    }
    for row in el.attribute_rows()? {
        w.attribute(&row.name, &row.value)?;
    }
    for n in &kids {
        match n.kind() {
            NodeKind::Element => {
                let child = n.element().expect("element node");
                write_element(w, &child, mixed)?;
            }
            NodeKind::Text => {
                if let Some(t) = n.text() {
                    w.text(t)?;
                }
            }
            NodeKind::CData => {
                if let Some(t) = n.text() {
                    w.cdata(t)?;
                }
            }
            NodeKind::Comment => {
                if let Some(t) = n.text() {
                    w.comment(t)?;
                }
            }
            NodeKind::Pi => {
                let target = n.pi_target().unwrap_or("");
                let data = n.text().filter(|d| !d.is_empty());
                w.pi(target, data)?;
            }
            _ => {}
        }
    }
    w.end_element()
}

fn write_doc_to_string(doc: &Document, opts: &XmlWriterOptions) -> Result<String> {
    let mut w = XmlWriter::with_buffer(opts)?;
    w.start_document()?;
    if let Some(root) = doc.root() {
        write_element(&mut w, &root, false)?;
    }
    w.into_string()
}

fn parse(xml: &str) -> Document {
    Document::parse(xml.as_bytes()).expect("parse corpus document")
}

/* ============================================================================
 * Byte-identity against serialize_with / serialize_with_options
 * ============================================================================ */

fn assert_identical_over_corpus(options: SerializeOptions) {
    for xml in DOCS {
        let doc = parse(xml);
        let dom = serialize_with(&doc, &options).expect("DOM serialize");
        let streamed = write_doc_to_string(&doc, &XmlWriterOptions::new(options.clone()))
            .expect("streaming serialize");
        assert_eq!(streamed, dom, "doc: {xml} options: {options:?}");
    }
}

#[test]
fn compact_identical_to_serialize_with() {
    assert_identical_over_corpus(SerializeOptions::default());
}

#[test]
fn declaration_identical_to_serialize_with() {
    assert_identical_over_corpus(SerializeOptions {
        xml_declaration: true,
        ..SerializeOptions::default()
    });
}

#[test]
fn pretty_identical_to_serialize_with() {
    for indent in [2, 4] {
        assert_identical_over_corpus(SerializeOptions {
            indent,
            ..SerializeOptions::default()
        });
    }
}

#[test]
fn expand_empty_identical_to_serialize_with() {
    for indent in [0, 2] {
        assert_identical_over_corpus(SerializeOptions {
            indent,
            expand_empty: true,
            ..SerializeOptions::default()
        });
    }
}

#[test]
fn pretty_declaration_identical_to_serialize_with() {
    assert_identical_over_corpus(SerializeOptions {
        indent: 2,
        xml_declaration: true,
        expand_empty: true,
        ..SerializeOptions::default()
    });
}

#[test]
fn identical_to_serialize_with_options_shapes() {
    for xml in DOCS {
        let doc = parse(xml);
        for indent in [0, 2] {
            for decl in [false, true] {
                for expand in [false, true] {
                    let dom = serialize_with_options(&doc, indent, decl, expand).unwrap();
                    let streamed = write_doc_to_string(
                        &doc,
                        &XmlWriterOptions::new(SerializeOptions {
                            indent,
                            xml_declaration: decl,
                            expand_empty: expand,
                            ..SerializeOptions::default()
                        }),
                    )
                    .unwrap();
                    assert_eq!(streamed, dom, "doc: {xml} i={indent} d={decl} e={expand}");
                }
            }
        }
    }
}

#[test]
fn identical_to_document_serialize_default() {
    for xml in DOCS {
        let doc = parse(xml);
        let dom = doc.serialize().unwrap();
        let streamed = write_doc_to_string(&doc, &XmlWriterOptions::default()).unwrap();
        assert_eq!(streamed, dom, "doc: {xml}");
    }
}

#[test]
fn forced_xml_method_is_accepted() {
    let doc = parse(DOCS[0]);
    let opts = SerializeOptions {
        html_method: HtmlMethod::Xml,
        ..SerializeOptions::default()
    };
    let dom = serialize_with(&doc, &opts).unwrap();
    let streamed = write_doc_to_string(&doc, &XmlWriterOptions::new(opts)).unwrap();
    assert_eq!(streamed, dom);
}

/* ============================================================================
 * Declaration, DOCTYPE, BOM, line endings, indent unit
 * ============================================================================ */

#[test]
fn declaration_and_standalone_match_dom() {
    let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
               <r><a/></r>";
    let doc = parse(xml);
    let opts = SerializeOptions {
        xml_declaration: true,
        ..SerializeOptions::default()
    };
    let dom = serialize_with(&doc, &opts).unwrap();
    assert_eq!(
        dom,
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><r><a/></r>"
    );
    let wopts = XmlWriterOptions {
        standalone: Some(true),
        ..XmlWriterOptions::new(opts)
    };
    assert_eq!(write_doc_to_string(&doc, &wopts).unwrap(), dom);
}

#[test]
fn declaration_forms() {
    // no encoding attribute when encoding is None
    let opts = XmlWriterOptions {
        options: SerializeOptions {
            xml_declaration: true,
            indent: 2,
            ..SerializeOptions::default()
        },
        encoding: None,
        xml_version: Some("1.1".to_string()),
        standalone: Some(false),
        ..XmlWriterOptions::default()
    };
    let mut w = XmlWriter::with_buffer(&opts).unwrap();
    w.start_document().unwrap();
    w.empty_element(None, "r").unwrap();
    assert_eq!(
        w.into_string().unwrap(),
        "<?xml version=\"1.1\" standalone=\"no\"?>\n<r/>"
    );

    // explicit declaration() with the default encoding
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.declaration().unwrap();
    w.empty_element(None, "r").unwrap();
    assert_eq!(
        w.into_string().unwrap(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><r/>"
    );
}

#[test]
fn bom_prefix() {
    let opts = XmlWriterOptions {
        bom: true,
        options: SerializeOptions {
            xml_declaration: true,
            ..SerializeOptions::default()
        },
        ..XmlWriterOptions::default()
    };
    let mut w = XmlWriter::with_buffer(&opts).unwrap();
    w.start_document().unwrap();
    w.empty_element(None, "r").unwrap();
    let bytes = w.into_bytes().unwrap();
    assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
    assert_eq!(
        std::str::from_utf8(&bytes[3..]).unwrap(),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><r/>"
    );
}

#[test]
fn doctype_forms() {
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.doctype("root", None, Some("r.dtd"), None).unwrap();
    w.empty_element(None, "root").unwrap();
    assert_eq!(w.into_string().unwrap(), "<!DOCTYPE root SYSTEM \"r.dtd\"><root/>");

    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.doctype(
        "root",
        Some("-//X//DTD R 1.0//EN"),
        Some("http://x/r.dtd"),
        Some(" <!ELEMENT root EMPTY><!ENTITY y \"z\"> "),
    )
    .unwrap();
    w.empty_element(None, "root").unwrap();
    assert_eq!(
        w.into_string().unwrap(),
        "<!DOCTYPE root PUBLIC \"-//X//DTD R 1.0//EN\" \"http://x/r.dtd\" [\n\
         <!ELEMENT root EMPTY>\n<!ENTITY y \"z\">\n]><root/>"
    );
}

#[test]
fn doctype_matches_dom_layout() {
    let doc = parse(
        "<!DOCTYPE root SYSTEM \"r.dtd\" [<!ELEMENT root EMPTY><!ENTITY x \"y\">]>\n<root/>",
    );
    let dom = serialize_with(
        &doc,
        &SerializeOptions {
            indent: 2,
            ..SerializeOptions::default()
        },
    )
    .unwrap();
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::new(SerializeOptions {
        indent: 2,
        ..SerializeOptions::default()
    }))
    .unwrap();
    w.start_document().unwrap();
    w.doctype("root", None, Some("r.dtd"), Some("<!ELEMENT root EMPTY><!ENTITY x \"y\">"))
        .unwrap();
    write_element(&mut w, &doc.root().unwrap(), false).unwrap();
    assert_eq!(w.into_string().unwrap(), dom);
}

#[test]
fn line_ending_crlf() {
    let opts = XmlWriterOptions {
        options: SerializeOptions {
            indent: 2,
            ..SerializeOptions::default()
        },
        line_ending: Some("\r\n".to_string()),
        ..XmlWriterOptions::default()
    };
    let mut w = XmlWriter::with_buffer(&opts).unwrap();
    w.start_element(None, "r").unwrap();
    w.start_element(None, "a").unwrap();
    w.text("v").unwrap();
    w.end_element().unwrap();
    w.empty_element(None, "b").unwrap();
    w.end_element().unwrap();
    assert_eq!(w.into_string().unwrap(), "<r>\r\n  <a>v</a>\r\n  <b/>\r\n</r>");
}

#[test]
fn indent_unit_tab() {
    let opts = XmlWriterOptions {
        options: SerializeOptions {
            indent: 2,
            ..SerializeOptions::default()
        },
        indent_unit: Some("\t".to_string()),
        ..XmlWriterOptions::default()
    };
    let mut w = XmlWriter::with_buffer(&opts).unwrap();
    w.start_element(None, "r").unwrap();
    w.empty_element(None, "a").unwrap();
    w.start_element(None, "b").unwrap();
    w.empty_element(None, "c").unwrap();
    w.end_element().unwrap();
    w.end_element().unwrap();
    assert_eq!(
        w.into_string().unwrap(),
        "<r>\n\t<a/>\n\t<b>\n\t\t<c/>\n\t</b>\n</r>"
    );
    // sanity: the 2-space DOM rendering of the same tree
    let d2 = parse("<r><a/><b><c/></b></r>");
    assert!(serialize_with(
        &d2,
        &SerializeOptions {
            indent: 2,
            ..SerializeOptions::default()
        }
    )
    .unwrap()
    .contains("\n  <a/>\n  <b>\n    <c/>"));
}

/* ============================================================================
 * Event shapes
 * ============================================================================ */

#[test]
fn escaping_shapes() {
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.start_element(None, "a").unwrap();
    w.attribute("v", "a&b<c>d\"e'f\tg\nh\ri").unwrap();
    w.text("a&b<c>d'e\"f\rg").unwrap();
    w.raw("<raw>").unwrap();
    w.end_element().unwrap();
    assert_eq!(
        w.into_string().unwrap(),
        "<a v=\"a&amp;b&lt;c&gt;d&quot;e'f&#9;g&#10;h&#13;i\">\
         a&amp;b&lt;c&gt;d'e\"f&#13;g<raw></a>"
    );
}

#[test]
fn cdata_and_comment_and_pi() {
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.comment("top").unwrap();
    w.start_element(None, "r").unwrap();
    w.cdata("x]]>y").unwrap();
    w.comment("c").unwrap();
    w.pi("pi", Some("data")).unwrap();
    w.pi("bare", None).unwrap();
    w.end_element().unwrap();
    assert_eq!(
        w.into_string().unwrap(),
        "<!--top--><r><![CDATA[x]]]]><![CDATA[>y]]><!--c--><?pi data?><?bare?></r>"
    );
}

#[test]
fn namespaces_emit_before_attributes() {
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.start_element(Some("p"), "root").unwrap();
    w.attribute("id", "1").unwrap();
    w.ns_decl(Some("p"), "urn:p").unwrap();
    w.ns_decl(None, "urn:d").unwrap();
    w.end_element().unwrap();
    assert_eq!(
        w.into_string().unwrap(),
        "<p:root xmlns:p=\"urn:p\" xmlns=\"urn:d\" id=\"1\"/>"
    );
}

#[test]
fn empty_element_convenience_and_whitespace_roundtrip() {
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.empty_element(None, "a").unwrap();
    w.start_element(None, "r").unwrap();
    w.empty_element(None, "b").unwrap();
    w.end_element().unwrap();
    assert_eq!(w.into_string().unwrap(), "<a/><r><b/></r>");
}

#[test]
fn zero_length_text_is_noop() {
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.start_element(None, "a").unwrap();
    w.text("").unwrap();
    w.end_element().unwrap();
    assert_eq!(w.into_string().unwrap(), "<a/>");
}

#[test]
fn large_text_streams_in_chunks() {
    let big = "x".repeat(200_000);
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.start_element(None, "a").unwrap();
    w.text(&big).unwrap();
    w.end_element().unwrap();
    let out = w.into_string().unwrap();
    assert_eq!(out.len(), big.len() + 7);
    assert!(out.starts_with("<a>xxx"));
    assert!(out.ends_with("xxx</a>"));
}

/* ============================================================================
 * Errors and sinks
 * ============================================================================ */

struct FailAfter {
    limit: usize,
    written: usize,
}

impl io::Write for FailAfter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.written >= self.limit {
            return Err(io::Error::new(io::ErrorKind::Other, "boom"));
        }
        let n = buf.len().min(self.limit - self.written);
        self.written += n;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn sink_failure_is_sticky_io_error() {
    let mut w = XmlWriter::new(FailAfter { limit: 8, written: 0 }, &XmlWriterOptions::default())
        .unwrap();
    w.start_element(None, "a").unwrap();
    let big = "y".repeat(100_000);
    assert_eq!(w.text(&big), Err(Error::Io));
    // sticky
    assert_eq!(w.end_element(), Err(Error::Io));
    assert!(matches!(w.finish(), Err(Error::Io)));
}

#[test]
fn finish_returns_the_sink() {
    let mut w = XmlWriter::new(Vec::new(), &XmlWriterOptions::default()).unwrap();
    w.start_element(None, "a").unwrap();
    w.attribute("k", "v").unwrap();
    w.end_element().unwrap();
    assert_eq!(w.finish().unwrap(), b"<a k=\"v\"/>".to_vec());
}

#[test]
fn misuse_statuses() {
    // end_element with nothing open
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    assert_eq!(w.end_element(), Err(Error::InvalidArg));
    // sticky: the next call reports the same status
    assert_eq!(w.empty_element(None, "a"), Err(Error::InvalidArg));

    // attribute after content
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.start_element(None, "a").unwrap();
    w.text("x").unwrap();
    assert_eq!(w.attribute("late", "1"), Err(Error::InvalidArg));

    // attribute / ns_decl at the top level
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    assert_eq!(w.attribute("a", "1"), Err(Error::InvalidArg));
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    assert_eq!(w.ns_decl(Some("p"), "urn:p"), Err(Error::InvalidArg));

    // doctype / declaration inside an element
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.start_element(None, "a").unwrap();
    assert_eq!(w.doctype("a", None, None, None), Err(Error::InvalidArg));
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.start_element(None, "a").unwrap();
    assert_eq!(w.declaration(), Err(Error::InvalidArg));

    // start_document twice
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    w.start_document().unwrap();
    assert_eq!(w.start_document(), Err(Error::InvalidArg));

    // empty element name
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    assert_eq!(w.start_element(None, ""), Err(Error::NullArg));

    // NUL in a name is rejected by the CString conversion
    let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
    assert_eq!(w.start_element(None, "a\0b"), Err(Error::InvalidArg));
}

#[test]
fn html_method_is_rejected() {
    let opts = XmlWriterOptions::new(SerializeOptions {
        html_method: HtmlMethod::Html,
        ..SerializeOptions::default()
    });
    assert_eq!(
        XmlWriter::with_buffer(&opts).err(),
        Some(Error::NotImplemented)
    );
}

/* ============================================================================
 * Throughput benchmark: streaming writer vs DOM serialize
 * ============================================================================ */

fn big_doc_xml(n: usize) -> String {
    let mut s = String::from("<items>");
    for i in 0..n {
        s.push_str(&format!(
            "<item id=\"i{i}\"><name>Item {i} &amp; more</name>\
             <qty unit=\"pcs\">{i}</qty>\
             <desc>description text for item number {i} with &lt;markup&gt; entities</desc>\
             </item>"
        ));
    }
    s.push_str("</items>");
    s
}

fn bench<F: FnMut()>(iters: u32, mut f: F) -> f64 {
    let t0 = Instant::now();
    for _ in 0..iters {
        f();
    }
    t0.elapsed().as_secs_f64() / iters as f64
}

/// Best-of-rounds per-iteration time (minimum, so machine load from
/// other processes inflates a round instead of the reported figure).
fn bench_min<F: FnMut()>(rounds: u32, iters: u32, mut f: F) -> f64 {
    let mut best = f64::INFINITY;
    for _ in 0..rounds {
        let s = bench(iters, &mut f);
        if s < best {
            best = s;
        }
    }
    best
}

#[test]
fn throughput_vs_dom_serialize() {
    const N: usize = 4000;
    const ITERS: u32 = 8;
    const ROUNDS: u32 = 5;
    let xml = big_doc_xml(N);
    let doc = Document::parse(xml.as_bytes()).unwrap();
    let opts = SerializeOptions::default();

    // correctness first: streaming replay equals DOM serialize
    let dom_out = serialize_with(&doc, &opts).unwrap();
    let streamed_out = write_doc_to_string(&doc, &XmlWriterOptions::new(opts.clone())).unwrap();
    assert_eq!(streamed_out, dom_out);
    let bytes = dom_out.len() as f64;
    let mb = bytes / (1024.0 * 1024.0);

    // 1. DOM serialize_with (compact)
    let dom_secs = bench_min(ROUNDS, ITERS,|| {
        let s = serialize_with(&doc, &opts).unwrap();
        std::hint::black_box(&s);
    });

    // 2. Streaming writer replaying the DOM through the event API
    let replay_secs = bench_min(ROUNDS, ITERS,|| {
        let mut w = XmlWriter::with_buffer(&XmlWriterOptions::new(opts.clone())).unwrap();
        w.start_document().unwrap();
        write_element(&mut w, &doc.root().unwrap(), false).unwrap();
        std::hint::black_box(w.into_bytes().unwrap());
    });

    // 3. Streaming writer fed from a pre-built model (no DOM, no format!)
    let ids: Vec<String> = (0..N).map(|i| format!("i{i}")).collect();
    let names: Vec<String> = (0..N).map(|i| format!("Item {i} & more")).collect();
    let qtys: Vec<String> = (0..N).map(|i| i.to_string()).collect();
    let descs: Vec<String> = (0..N)
        .map(|i| format!("description text for item number {i} with <markup> entities"))
        .collect();
    let model_secs = bench_min(ROUNDS, ITERS,|| {
        let mut w = XmlWriter::with_buffer(&XmlWriterOptions::new(opts.clone())).unwrap();
        w.start_element(None, "items").unwrap();
        for i in 0..N {
            w.start_element(None, "item").unwrap();
            w.attribute("id", &ids[i]).unwrap();
            w.start_element(None, "name").unwrap();
            w.text(&names[i]).unwrap();
            w.end_element().unwrap();
            w.start_element(None, "qty").unwrap();
            w.attribute("unit", "pcs").unwrap();
            w.text(&qtys[i]).unwrap();
            w.end_element().unwrap();
            w.start_element(None, "desc").unwrap();
            w.text(&descs[i]).unwrap();
            w.end_element().unwrap();
            w.end_element().unwrap();
        }
        w.end_element().unwrap();
        std::hint::black_box(w.into_bytes().unwrap());
    });

    // 4. pretty (indent 2): DOM vs writer replay
    let popts = SerializeOptions {
        indent: 2,
        ..SerializeOptions::default()
    };
    let pdom_out = serialize_with(&doc, &popts).unwrap();
    let pstreamed = write_doc_to_string(&doc, &XmlWriterOptions::new(popts.clone())).unwrap();
    assert_eq!(pstreamed, pdom_out);
    let pdom_secs = bench_min(ROUNDS, ITERS,|| {
        let s = serialize_with(&doc, &popts).unwrap();
        std::hint::black_box(&s);
    });
    let preplay_secs = bench_min(ROUNDS, ITERS,|| {
        let mut w = XmlWriter::with_buffer(&XmlWriterOptions::new(popts.clone())).unwrap();
        w.start_document().unwrap();
        write_element(&mut w, &doc.root().unwrap(), false).unwrap();
        std::hint::black_box(w.into_bytes().unwrap());
    });

    let rate = |secs: f64, mult: f64| mb * mult / secs;
    eprintln!(
        "xml-writer bench: document {:.2} MiB ({} bytes), best of {} x {} iterations",
        mb, bytes, ROUNDS, ITERS
    );
    eprintln!(
        "  compact: DOM serialize_with {:>8.2} ms ({:>7.1} MiB/s) | writer replay {:>8.2} ms ({:>7.1} MiB/s, {:.2}x) | writer model {:>8.2} ms ({:>7.1} MiB/s, {:.2}x)",
        dom_secs * 1e3,
        rate(dom_secs, 1.0),
        replay_secs * 1e3,
        rate(replay_secs, 1.0),
        dom_secs / replay_secs,
        model_secs * 1e3,
        rate(model_secs, 1.0),
        dom_secs / model_secs
    );
    eprintln!(
        "  pretty : DOM serialize_with(indent=2) {:>8.2} ms ({:>7.1} MiB/s) | writer replay {:>8.2} ms ({:>7.1} MiB/s, {:.2}x)  [output {:.2} MiB]",
        pdom_secs * 1e3,
        rate(pdom_secs, 1.0),
        preplay_secs * 1e3,
        rate(preplay_secs, 1.0),
        pdom_secs / preplay_secs,
        pdom_out.len() as f64 / (1024.0 * 1024.0)
    );
}
