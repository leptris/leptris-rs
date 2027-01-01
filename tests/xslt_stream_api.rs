//! Streaming XSLT 3.0 (leptris#2684): the Rust wrapper over
//! `leptris_xslt_check_streamable`, `leptris_xslt_apply_stream` and
//! `leptris_xslt_apply_stream_file` — streamability check, buffered and
//! chunked sinks, file source, capture limit and error mapping.

use leptris::xslt::{last_stream_error, StreamOptions, Stylesheet};
use leptris::{Document, Error};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const KXSL: &str = "xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\"";

fn sheet30(body: &str) -> Vec<u8> {
    format!("<xsl:stylesheet {KXSL} version=\"3.0\">{body}</xsl:stylesheet>").into_bytes()
}

fn records_sheet() -> Vec<u8> {
    sheet30(
        "<xsl:output omit-xml-declaration=\"yes\"/>\
         <xsl:mode streamable=\"yes\"/>\
         <xsl:template match=\"/\">\
         <out><xsl:apply-templates select=\"records/record\"/></out>\
         </xsl:template>\
         <xsl:template match=\"record\">\
         <rec id=\"{@id}\"><name><xsl:value-of select=\"name\"/></name>\
         <xsl:if test=\"price &gt; 10\"><hi/></xsl:if></rec>\
         </xsl:template>",
    )
}

fn plain_sheet() -> Vec<u8> {
    sheet30(
        "<xsl:output omit-xml-declaration=\"yes\"/>\
         <xsl:template match=\"/\"><out/></xsl:template>",
    )
}

const RECORDS_XML: &[u8] = b"<records>\
    <record id='1'><name>Alpha</name><price>5</price></record>\
    <record id='2'><name>Beta</name><price>20</price></record>\
    </records>";

const RECORDS_OUT: &[u8] = b"<out><rec id=\"1\"><name>Alpha</name></rec>\
    <rec id=\"2\"><name>Beta</name><hi/></rec></out>";

fn unique_temp_path(tag: &str) -> PathBuf {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!(
        "leptris-rs-stream-{}-{}-{}.xml",
        std::process::id(),
        tag,
        n
    ))
}

/* ---------------- streamable transform + tree-path parity ---------------- */

#[test]
fn stream_matches_tree_path_byte_for_byte() {
    let style = Stylesheet::compile(&records_sheet()).expect("compile");
    let doc = Document::parse(RECORDS_XML).expect("parse");

    let streamed = style
        .apply_stream(RECORDS_XML, &StreamOptions::default())
        .expect("stream");
    let tree = style.apply_string(&doc).expect("tree apply string");
    assert_eq!(streamed, RECORDS_OUT, "streamed bytes");
    assert_eq!(
        streamed,
        tree.as_bytes(),
        "streamed output must match the tree path byte for byte"
    );

    // The result tree API agrees on structure as well.
    let tree_doc = style.apply(&doc).expect("apply tree");
    assert_eq!(
        tree_doc.serialize().expect("serialize"),
        String::from_utf8(RECORDS_OUT.to_vec()).unwrap()
    );
}

#[test]
fn stream_declaration_matches_tree_path_when_not_omitted() {
    let style = Stylesheet::compile(&sheet30(
        "<xsl:mode streamable=\"yes\"/>\
         <xsl:template match=\"/\">\
         <out><xsl:apply-templates select=\"records/record\"/></out>\
         </xsl:template>\
         <xsl:template match=\"record\"><r><xsl:value-of select=\"@id\"/></r></xsl:template>",
    ))
    .expect("compile");
    let doc = Document::parse(RECORDS_XML).expect("parse");
    let streamed = style
        .apply_stream(RECORDS_XML, &StreamOptions::default())
        .expect("stream");
    let tree = style.apply_string(&doc).expect("tree apply string");
    assert!(
        streamed.starts_with(b"<?xml version=\"1.0\"?>\n"),
        "stream must emit the declaration: {}",
        String::from_utf8_lossy(&streamed[..streamed.len().min(60)])
    );
    assert_eq!(
        String::from_utf8(streamed).unwrap(),
        tree,
        "declaration-prefixed stream must match the tree path"
    );
}

/* ---------------- streamability check ---------------- */

#[test]
fn check_streamable_accepts_streamable_and_plain_stylesheets() {
    let streamable = Stylesheet::compile(&records_sheet()).expect("compile");
    streamable
        .check_streamable()
        .expect("streamable sheet passes");
    assert!(last_stream_error().is_none());

    // A stylesheet with no xsl:mode streamable="yes" declarations
    // always passes the static check (engine contract).
    let plain = Stylesheet::compile(&plain_sheet()).expect("compile plain sheet");
    plain
        .check_streamable()
        .expect("plain sheet passes the check");
    assert!(last_stream_error().is_none());
}

#[test]
fn grounded_violation_in_a_streamable_mode_fails_compile_with_xtse3430() {
    // The engine runs the grounded-expression check at compile time
    // too, so a violating stylesheet never yields a handle; the
    // diagnostic lands on the parse-error channel as XTSE3430. A
    // compiled handle therefore always passes check_streamable().
    let res = Stylesheet::compile(&sheet30(
        "<xsl:mode streamable=\"yes\"/>\
         <xsl:template match=\"/\"><out><xsl:value-of select=\"//x\"/></out></xsl:template>",
    ));
    match res {
        Err(Error::Xpath) => {}
        Err(e) => panic!("expected Error::Xpath, got {e:?}"),
        Ok(_) => panic!("a non-grounded template in a streamable mode must not compile"),
    }
    let msg = leptris::last_parse_error()
        .expect("engine recorded the compile diagnostic")
        .message;
    assert!(msg.contains("XTSE3430"), "diagnostic: {msg}");
    assert!(msg.contains("'//'"), "diagnostic: {msg}");
}

#[test]
fn require_streamable_flag_rejects_sheet_without_streamable_mode() {
    let style = Stylesheet::compile(&plain_sheet()).expect("compile");
    let xml = b"<r/>";

    // Default options: no streamable requirement, transform runs.
    let out = style
        .apply_stream(xml, &StreamOptions::default())
        .expect("default stream of a plain sheet");
    assert_eq!(out, b"<out/>");

    // The flag demands an xsl:mode streamable="yes" declaration.
    let res = style.apply_stream(xml, &StreamOptions::new().require_streamable(true));
    assert!(
        matches!(&res, Err(Error::Xpath)),
        "require_streamable must reject a plain sheet: {res:?}"
    );
    let msg = last_stream_error().expect("diagnostic recorded");
    assert!(msg.contains("XTSE3430"), "diagnostic: {msg}");
    assert!(msg.contains("require_streamable"), "diagnostic: {msg}");

    // A streamable stylesheet satisfies the flag.
    let streamable = Stylesheet::compile(&records_sheet()).expect("compile");
    let out = streamable
        .apply_stream(RECORDS_XML, &StreamOptions::new().require_streamable(true))
        .expect("streamable sheet with flag");
    assert_eq!(out, RECORDS_OUT);
    assert!(last_stream_error().is_none());
}

/* ---------------- chunked sink / writer delivery ---------------- */

#[test]
fn chunked_sink_receives_multiple_bounded_chunks_matching_buffered() {
    let style = Stylesheet::compile(&sheet30(
        "<xsl:output omit-xml-declaration=\"yes\"/>\
         <xsl:mode streamable=\"yes\"/>\
         <xsl:template match=\"/\">\
         <out><xsl:apply-templates select=\"records/record\"/></out>\
         </xsl:template>\
         <xsl:template match=\"record\">\
         <r id=\"{@id}\"><xsl:value-of select=\"v\"/></r>\
         </xsl:template>",
    ))
    .expect("compile");
    let mut xml = String::from("<records>");
    for i in 0..200 {
        xml.push_str(&format!("<record id='{i}'><v>{}</v></record>", i * 2));
    }
    xml.push_str("</records>");
    let xml = xml.into_bytes();

    let opts = StreamOptions::new().output_chunk(64);
    let buffered = style.apply_stream(&xml, &opts).expect("buffered stream");
    let default_buf = style
        .apply_stream(&xml, &StreamOptions::default())
        .expect("default stream");
    assert_eq!(
        buffered, default_buf,
        "output_chunk must not change the bytes"
    );
    let doc = Document::parse(&xml).expect("parse");
    assert_eq!(
        buffered,
        style.apply_string(&doc).expect("tree").as_bytes(),
        "chunked and default streams must match the tree path"
    );

    let mut chunks: Vec<Vec<u8>> = Vec::new();
    style
        .apply_stream_with_sink(&xml, &opts, |chunk| {
            chunks.push(chunk.to_vec());
            Ok(())
        })
        .expect("chunked stream");
    assert!(
        chunks.len() > 1,
        "expected multiple chunks, got {}",
        chunks.len()
    );
    let max_chunk = chunks.iter().map(Vec::len).max().unwrap();
    assert!(
        max_chunk <= 64 + 256,
        "chunk size must stay bounded by the flush threshold (max {max_chunk})"
    );
    let joined: Vec<u8> = chunks.iter().flatten().copied().collect();
    assert_eq!(joined, buffered, "chunk concatenation must equal buffered");

    let mut via_writer = Vec::new();
    style
        .apply_stream_to(&xml, &opts, &mut via_writer)
        .expect("writer stream");
    assert_eq!(via_writer, buffered, "writer output must equal buffered");
}

/* ---------------- file source ---------------- */

#[test]
fn apply_stream_file_matches_memory_and_writer_variants() {
    let style = Stylesheet::compile(&records_sheet()).expect("compile");
    let path = unique_temp_path("records");
    std::fs::write(&path, RECORDS_XML).expect("write temp xml");
    let opts = StreamOptions::new().output_chunk(16);

    let from_file = style.apply_stream_file(&path, &opts).expect("file stream");
    let from_mem = style.apply_stream(RECORDS_XML, &opts).expect("mem stream");
    assert_eq!(from_file, from_mem);
    assert_eq!(from_file, RECORDS_OUT);

    let mut from_file_to = Vec::new();
    style
        .apply_stream_file_to(&path, &opts, &mut from_file_to)
        .expect("file to writer");
    assert_eq!(from_file_to, from_file);

    let mut chunk_count = 0usize;
    let mut from_file_sink = Vec::new();
    style
        .apply_stream_file_with_sink(&path, &opts, |chunk| {
            chunk_count += 1;
            from_file_sink.extend_from_slice(chunk);
            Ok(())
        })
        .expect("file with sink");
    assert_eq!(from_file_sink, from_file);
    assert!(chunk_count > 1, "expected chunked file delivery");

    let _ = std::fs::remove_file(&path);

    // A missing source file is an IO error with a diagnostic.
    let missing = unique_temp_path("missing");
    let res = style.apply_stream_file(&missing, &opts);
    assert!(
        matches!(&res, Err(Error::Io)),
        "missing file must report Error::Io: {res:?}"
    );
    let msg = last_stream_error().expect("diagnostic recorded");
    assert!(msg.contains("cannot open"), "diagnostic: {msg}");
}

/* ---------------- error mapping ---------------- */

#[test]
fn malformed_source_is_a_parse_error() {
    let style = Stylesheet::compile(&records_sheet()).expect("compile");
    let res = style.apply_stream(b"<records><record></records>", &StreamOptions::default());
    assert!(
        matches!(&res, Err(Error::Parse)),
        "malformed source must report Error::Parse: {res:?}"
    );
    let msg = last_stream_error().expect("diagnostic recorded");
    assert!(!msg.is_empty(), "diagnostic must be non-empty");

    // A subsequent successful transform clears the diagnostic slot.
    style
        .apply_stream(RECORDS_XML, &StreamOptions::default())
        .expect("stream");
    assert!(last_stream_error().is_none());
}

#[test]
fn capture_limit_overflow_is_not_supported() {
    let style = Stylesheet::compile(&sheet30(
        "<xsl:output omit-xml-declaration=\"yes\"/>\
         <xsl:mode streamable=\"yes\"/>\
         <xsl:template match=\"/\">\
         <out><xsl:apply-templates select=\"item\"/></out>\
         </xsl:template>\
         <xsl:template match=\"item\">\
         <i><xsl:value-of select=\"blob\"/></i>\
         </xsl:template>",
    ))
    .expect("compile");
    let mut xml = String::from("<item><blob>");
    xml.push_str(&"x".repeat(2000));
    xml.push_str("</blob></item>");
    let xml = xml.into_bytes();

    // Default (1 MiB) capture limit: the 2 KiB subtree succeeds.
    let ok = style
        .apply_stream(&xml, &StreamOptions::default())
        .expect("under default capture limit");
    assert!(String::from_utf8_lossy(&ok).contains("<i>xxx"), "output");

    // A 200-byte capture limit overflows the materialized subtree.
    let res = style.apply_stream(&xml, &StreamOptions::new().capture_limit(200));
    assert!(
        matches!(&res, Err(Error::Unknown(-9))),
        "capture limit must map LEPTRIS_ERROR_NOT_SUPPORTED: {res:?}"
    );
    let msg = last_stream_error().expect("diagnostic recorded");
    assert!(msg.contains("capture limit"), "diagnostic: {msg}");
}

#[test]
fn sink_error_aborts_with_the_sink_error_and_panic_is_caught() {
    let style = Stylesheet::compile(&records_sheet()).expect("compile");
    let opts = StreamOptions::new().output_chunk(8);

    // Returning Err from the sink aborts the transform and surfaces the
    // closure's error class.
    let mut seen = 0usize;
    let res = style.apply_stream_with_sink(RECORDS_XML, &opts, |_chunk| {
        seen += 1;
        Err(Error::Xpath)
    });
    assert!(
        matches!(&res, Err(Error::Xpath)),
        "sink error must surface its error class: {res:?}"
    );
    assert_eq!(seen, 1, "the engine stops after the sink aborts");
    assert!(last_stream_error().is_some());

    // A panicking sink must not unwind across the C boundary: it fails
    // as an IO sink error with a recorded message.
    let res = style.apply_stream_with_sink(RECORDS_XML, &opts, |_chunk| -> leptris::Result<()> {
        panic!("sink kaboom")
    });
    assert!(
        matches!(&res, Err(Error::Io)),
        "panic in sink must surface as Error::Io: {res:?}"
    );
    let msg = last_stream_error().expect("diagnostic recorded");
    assert!(msg.contains("panicked"), "diagnostic: {msg}");
}

#[test]
fn writer_failure_maps_to_io_error_with_message() {
    struct FailingWriter;
    impl std::io::Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("disk full"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    let style = Stylesheet::compile(&records_sheet()).expect("compile");
    let mut w = FailingWriter;
    let res = style.apply_stream_to(RECORDS_XML, &StreamOptions::default(), &mut w);
    assert!(
        matches!(&res, Err(Error::Io)),
        "writer failure must report Error::Io: {res:?}"
    );
    let msg = last_stream_error().expect("diagnostic recorded");
    assert!(msg.contains("disk full"), "diagnostic: {msg}");
}

/* ---------------- options + xslt30 lane ---------------- */

#[test]
fn stream_options_default_and_setters() {
    assert_eq!(StreamOptions::new(), StreamOptions::default());
    let custom = StreamOptions::new()
        .require_streamable(true)
        .output_chunk(256)
        .capture_limit(2048);
    assert_ne!(custom, StreamOptions::default());
    // 0 selects the engine defaults, so these are equivalent to unset.
    assert_eq!(
        StreamOptions::new().output_chunk(0).capture_limit(0),
        StreamOptions::default()
    );
    assert_eq!(
        StreamOptions::default().require_streamable(false),
        StreamOptions::default()
    );
}

#[test]
fn xslt30_lane_exposes_the_streaming_api() {
    let style = leptris::xslt30::Stylesheet::compile(&records_sheet()).expect("compile");
    let opts = leptris::xslt30::StreamOptions::default();
    assert_eq!(
        style.apply_stream(RECORDS_XML, &opts).expect("stream"),
        RECORDS_OUT
    );
    assert!(leptris::xslt30::last_stream_error().is_none());
}
