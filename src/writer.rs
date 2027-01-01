//! Streaming / incremental XML writer (leptris-rs#215) — the safe
//! wrapper over the engine's `leptris_xml_writer_*` face
//! (`include/leptris/dom/serialize.h`, engine v1.10.38+).
//!
//! A host that builds XML from its own model (moxml, LutaML, …)
//! writes the document in one pass as a stream of events — open/close
//! tags, namespace declarations, attributes, text, CDATA, comments,
//! PIs, raw fragments — without materializing a DOM or an intermediate
//! `String`. Bytes are buffered by the engine and pushed to the sink
//! (`io::Write`, [`Vec<u8>`], …) in large chunks.
//!
//! For the same settings the output is byte-identical to
//! [`serialize_with`](crate::serialize_with) /
//! [`serialize_with_options`](crate::serialize_with_options): the
//! writer reuses the engine serializer's escaping, indentation,
//! empty-element, declaration, DOCTYPE and line-ending rules. Like the
//! DOM serializer it is a lexical emitter — namespace declarations are
//! written exactly as passed to [`XmlWriter::ns_decl`], in call order,
//! with no namespace fixup or inheritance.
//!
//! ```
//! use leptris::{XmlWriter, XmlWriterOptions};
//!
//! let mut w = XmlWriter::with_buffer(&XmlWriterOptions::default()).unwrap();
//! w.start_element(None, "root").unwrap();
//! w.start_element(Some("p"), "para").unwrap();
//! w.ns_decl(Some("p"), "urn:example").unwrap();
//! w.attribute("id", "1").unwrap();
//! w.text("hello & goodbye").unwrap();
//! w.end_element().unwrap();
//! w.end_element().unwrap();
//! assert_eq!(
//!     w.into_string().unwrap(),
//!     "<root><p:para xmlns:p=\"urn:example\" id=\"1\">hello &amp; goodbye</p:para></root>"
//! );
//! ```
//!
//! Pretty-printing (`indent > 0`) follows the engine's `#534` layout:
//! text content is written inline; element/comment/PI children are
//! laid out one per indented line; mixed content stays inline through
//! its whole subtree. Pass [`XmlWriter::start_element_mixed`] for a
//! mixed-content element that does not start with text (the DOM
//! serializer decides "mixed" from the complete child list).

use std::ffi::CString;
use std::io;
use std::mem::MaybeUninit;
use std::os::raw::{c_char, c_int, c_void};

use crate::{ffi, Error, HtmlMethod, Result, SerializeOptions};

const ERRBUF_LEN: usize = 256;

/// NUL-terminated argument for the C surface. Short names and values
/// (the common case) live in a stack buffer — no per-event malloc.
struct Arg {
    heap: Option<CString>,
    inline: [u8; Arg::INLINE],
}

impl Arg {
    const INLINE: usize = 64;

    fn new(s: &str) -> Result<Arg> {
        let bytes = s.as_bytes();
        if bytes.contains(&0) {
            return Err(Error::InvalidArg);
        }
        if bytes.len() < Arg::INLINE {
            let mut inline = [0u8; Arg::INLINE];
            inline[..bytes.len()].copy_from_slice(bytes);
            Ok(Arg {
                heap: None,
                inline,
            })
        } else {
            let c = CString::new(bytes).map_err(|_| Error::InvalidArg)?;
            Ok(Arg {
                heap: Some(c),
                inline: [0u8; Arg::INLINE],
            })
        }
    }

    fn ptr(&self) -> *const c_char {
        match &self.heap {
            Some(c) => c.as_ptr(),
            None => self.inline.as_ptr() as *const c_char,
        }
    }
}

fn arg_opt(value: Option<&str>) -> Result<Option<Arg>> {
    match value {
        None => Ok(None),
        Some(s) => Ok(Some(Arg::new(s)?)),
    }
}

fn ptr_opt(o: &Option<Arg>) -> *const c_char {
    match o {
        Some(a) => a.ptr(),
        None => std::ptr::null(),
    }
}

/// One sink trampoline per `W`; the boxed `SinkState` is the
/// `user_data` pointer the engine hands back on every write.
struct SinkState<W: io::Write> {
    sink: W,
    error: Option<io::Error>,
}

unsafe extern "C" fn sink_trampoline<W: io::Write>(
    user_data: *mut c_void,
    data: *const c_char,
    len: usize,
) -> usize {
    if user_data.is_null() {
        return 0;
    }
    let state = &mut *(user_data as *mut SinkState<W>);
    if state.error.is_some() {
        return 0;
    }
    if len == 0 {
        return 0;
    }
    if data.is_null() {
        state.error = Some(io::Error::new(
            io::ErrorKind::InvalidInput,
            "null chunk from xml writer",
        ));
        return 0;
    }
    let bytes = std::slice::from_raw_parts(data as *const u8, len);
    match state.sink.write_all(bytes) {
        Ok(()) => len,
        Err(e) => {
            state.error = Some(e);
            0
        }
    }
}

/// Options for [`XmlWriter`].
///
/// The first field is the crate's [`SerializeOptions`] (`indent`,
/// `xml_declaration`, `expand_empty`) so a writer is configured from
/// the same option block as [`serialize_with`](crate::serialize_with).
/// The remaining fields cover the declaration, layout and line-ending
/// knobs the DOM serializer reads from the document itself.
///
/// The default matches `serialize_with` on a declaration-less XML
/// document: compact, no declaration, and — when a declaration is
/// requested — `version="1.0" encoding="UTF-8"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlWriterOptions {
    /// `indent`, `xml_declaration`, `expand_empty`. The HTML method
    /// (`HtmlMethod::Html`) and `indent_html` are not supported by the
    /// streaming writer — [`XmlWriter::new`] answers
    /// [`Error::NotImplemented`].
    pub options: SerializeOptions,
    /// Encoding name written in the declaration (`None` omits the
    /// attribute). Default `Some("UTF-8")` like `serialize_with`.
    pub encoding: Option<String>,
    /// XML version in the declaration (`None` = `"1.0"`).
    pub xml_version: Option<String>,
    /// `standalone`: `None` omits it; `Some(true)` writes `"yes"`,
    /// `Some(false)` writes `"no"`.
    pub standalone: Option<bool>,
    /// Indent unit string per depth level (leptris#633); `None` =
    /// `options.indent` spaces. Requires `indent > 0`.
    pub indent_unit: Option<String>,
    /// Formatter line ending; `None` = `"\n"` (e.g. `Some("\r\n")`).
    pub line_ending: Option<String>,
    /// Prefix the document with a UTF-8 BOM (`EF BB BF`) in
    /// [`XmlWriter::start_document`].
    pub bom: bool,
}

impl Default for XmlWriterOptions {
    fn default() -> Self {
        XmlWriterOptions {
            options: SerializeOptions::default(),
            encoding: Some("UTF-8".to_string()),
            xml_version: None,
            standalone: None,
            indent_unit: None,
            line_ending: None,
            bom: false,
        }
    }
}

impl XmlWriterOptions {
    /// Writer options from a [`SerializeOptions`] block (the other
    /// knobs at their defaults: `UTF-8` declaration encoding).
    pub fn new(options: SerializeOptions) -> Self {
        XmlWriterOptions {
            options,
            ..XmlWriterOptions::default()
        }
    }
}

/// Incremental XML serializer writing to a [`std::io::Write`] sink.
///
/// The engine owns the frame stack and a 64 KiB output buffer; bytes
/// reach `W` in chunks. `finish` flushes and returns the sink; `drop`
/// flushes best-effort and frees the engine writer.
///
/// Not `Send` — one writer per thread, like the other builder faces.
pub struct XmlWriter<W: io::Write> {
    raw: *mut ffi::LeptrisXmlWriter,
    state: *mut SinkState<W>,
}

impl<W: io::Write> XmlWriter<W> {
    /// Create a writer pushing output into `sink`.
    ///
    /// Returns [`Error::NotImplemented`] when the options select the
    /// HTML serialization method (`HtmlMethod::Html` or `indent_html`):
    /// the streaming writer implements the XML method only.
    pub fn new(sink: W, options: &XmlWriterOptions) -> Result<XmlWriter<W>> {
        if options.options.html_method == HtmlMethod::Html || options.options.indent_html {
            return Err(Error::NotImplemented);
        }
        let enc = arg_opt(options.encoding.as_deref())?;
        let ver = arg_opt(options.xml_version.as_deref())?;
        let unit = arg_opt(options.indent_unit.as_deref())?;
        let le = arg_opt(options.line_ending.as_deref())?;

        let state = Box::into_raw(Box::new(SinkState {
            sink,
            error: None,
        }));
        let mut opts: ffi::LeptrisXmlWriterOptions = unsafe { std::mem::zeroed() };
        opts.struct_size = std::mem::size_of::<ffi::LeptrisXmlWriterOptions>();
        opts.indent = options.options.indent;
        opts.xml_declaration = options.options.xml_declaration as c_int;
        opts.encoding = ptr_opt(&enc);
        opts.xml_version = ptr_opt(&ver);
        opts.standalone = match options.standalone {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        };
        opts.indent_unit = ptr_opt(&unit);
        opts.expand_empty = options.options.expand_empty as c_int;
        opts.line_ending = ptr_opt(&le);
        opts.bom = options.bom as c_int;
        opts.write = Some(sink_trampoline::<W>);
        opts.user_data = state as *mut c_void;

        let mut raw: *mut ffi::LeptrisXmlWriter = std::ptr::null_mut();
        // The engine writes errbuf only on failure; nothing is read
        // back here, so the buffer need not be initialized.
        let mut err = MaybeUninit::<[c_char; ERRBUF_LEN]>::uninit();
        let st = unsafe {
            ffi::leptris_xml_writer_new(
                &opts,
                &mut raw,
                err.as_mut_ptr() as *mut c_char,
                ERRBUF_LEN,
            )
        };
        if st != ffi::LEPTRIS_OK || raw.is_null() {
            unsafe { drop(Box::from_raw(state)) };
            return Err(Error::from_status(st));
        }
        Ok(XmlWriter { raw, state })
    }

    /// Run one engine call against the raw writer, mapping the status.
    #[inline]
    fn call(
        &mut self,
        f: impl FnOnce(*mut ffi::LeptrisXmlWriter, *mut c_char, usize) -> c_int,
    ) -> Result<()> {
        let mut err = MaybeUninit::<[c_char; ERRBUF_LEN]>::uninit();
        let st = f(self.raw, err.as_mut_ptr() as *mut c_char, ERRBUF_LEN);
        if st != ffi::LEPTRIS_OK {
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// Write the prologue: UTF-8 BOM (when `bom` is set) and the XML
    /// declaration (when `xml_declaration` is set), plus a line ending
    /// in pretty mode. Call once, before any other output.
    pub fn start_document(&mut self) -> Result<()> {
        self.call(|w, e, n| unsafe { ffi::leptris_xml_writer_start_document(w, e, n) })
    }

    /// Write the XML declaration alone (`<?xml version="…" …?>`), plus
    /// a line ending in pretty mode. Same bytes `start_document`
    /// writes for the declaration; for explicit prologue control.
    pub fn declaration(&mut self) -> Result<()> {
        self.call(|w, e, n| unsafe { ffi::leptris_xml_writer_declaration(w, e, n) })
    }

    /// Write a DOCTYPE declaration (top level only): `<!DOCTYPE name
    /// [PUBLIC "…" ["…"] | SYSTEM "…"] [ [internal subset] ]>`. The
    /// internal subset is laid out one declaration per line like the
    /// DOM serializer; pretty mode adds a trailing line ending.
    pub fn doctype(
        &mut self,
        name: &str,
        public_id: Option<&str>,
        system_id: Option<&str>,
        internal_subset: Option<&str>,
    ) -> Result<()> {
        let name = Arg::new(name)?;
        let pid = arg_opt(public_id)?;
        let sid = arg_opt(system_id)?;
        let sub = arg_opt(internal_subset)?;
        self.call(|w, e, n| unsafe {
            ffi::leptris_xml_writer_doctype(
                w,
                name.ptr(),
                ptr_opt(&pid),
                ptr_opt(&sid),
                ptr_opt(&sub),
                e,
                n,
            )
        })
    }

    /// Begin an element: emits the lead indent (pretty mode), `<` and
    /// the qualified name (`prefix:local` when `prefix` is `Some`).
    /// The start tag stays pending until content is written:
    /// [`ns_decl`](Self::ns_decl) and [`attribute`](Self::attribute)
    /// are accepted until then. An element with no content collapses
    /// to `<name/>` (or `<name></name>` with `expand_empty`) on
    /// [`end_element`](Self::end_element).
    pub fn start_element(&mut self, prefix: Option<&str>, local: &str) -> Result<()> {
        self.start_element_flags(prefix, local, 0)
    }

    /// Begin an element whose content is mixed (non-whitespace text or
    /// CDATA). Only matters in pretty mode: declares the DOM
    /// serializer's mixed-content layout up front — all children
    /// inline, whitespace-only text preserved — for mixed content that
    /// does not start with text (e.g. `<p><b>x</b> tail</p>`).
    pub fn start_element_mixed(&mut self, prefix: Option<&str>, local: &str) -> Result<()> {
        self.start_element_flags(prefix, local, 1)
    }

    /// Begin an element with explicit flags: `0` or `1`
    /// (mixed content, same as [`start_element_mixed`]).
    pub fn start_element_flags(
        &mut self,
        prefix: Option<&str>,
        local: &str,
        mixed: u32,
    ) -> Result<()> {
        let pfx = arg_opt(prefix)?;
        let loc = Arg::new(local)?;
        self.call(|w, e, n| unsafe {
            ffi::leptris_xml_writer_start_element_flags(
                w,
                ptr_opt(&pfx),
                loc.ptr(),
                mixed,
                e,
                n,
            )
        })
    }

    /// End the current element (`</name>` / collapsed empty / text-only
    /// forms, with the DOM serializer's indentation and trailing line
    /// ending). [`Error::InvalidArg`] when no element is open.
    pub fn end_element(&mut self) -> Result<()> {
        self.call(|w, e, n| unsafe { ffi::leptris_xml_writer_end_element(w, e, n) })
    }

    /// Write a complete empty element (`<name/>` or `<name></name>`
    /// per `expand_empty`) at the current position.
    pub fn empty_element(&mut self, prefix: Option<&str>, local: &str) -> Result<()> {
        let pfx = arg_opt(prefix)?;
        let loc = Arg::new(local)?;
        self.call(|w, e, n| unsafe {
            ffi::leptris_xml_writer_empty_element(w, ptr_opt(&pfx), loc.ptr(), e, n)
        })
    }

    /// Declare a namespace on the pending start tag: `xmlns="uri"`
    /// (`prefix` `None`) or `xmlns:prefix="uri"`. Declarations emit in
    /// call order, before the element's attributes.
    pub fn ns_decl(&mut self, prefix: Option<&str>, uri: &str) -> Result<()> {
        let pfx = arg_opt(prefix)?;
        let u = Arg::new(uri)?;
        self.call(|w, e, n| unsafe {
            ffi::leptris_xml_writer_ns_decl(w, ptr_opt(&pfx), u.ptr(), e, n)
        })
    }

    /// Alias of [`ns_decl`](Self::ns_decl).
    pub fn namespace_decl(&mut self, prefix: Option<&str>, uri: &str) -> Result<()> {
        self.ns_decl(prefix, uri)
    }

    /// Add an attribute to the pending start tag: `name="value"`.
    /// `name` is the qualified name as written (`"id"`, `"xml:lang"`,
    /// `"xlink:href"`); the value is escaped like the DOM serializer
    /// (`& < > " \t \n \r` escaped, apostrophe raw).
    pub fn attribute(&mut self, name: &str, value: &str) -> Result<()> {
        let n = Arg::new(name)?;
        let v = Arg::new(value)?;
        self.call(|w, e, errcap| unsafe {
            ffi::leptris_xml_writer_attribute(w, n.ptr(), v.ptr(), e, errcap)
        })
    }

    /// Write character data: `& < >` entity-escaped, literal CR as
    /// `&#13;`, everything else raw. An empty string is a no-op.
    pub fn text(&mut self, text: &str) -> Result<()> {
        self.text_bytes(text.as_bytes())
    }

    /// [`text`](Self::text) for raw UTF-8 bytes.
    pub fn text_bytes(&mut self, bytes: &[u8]) -> Result<()> {
        self.call(|w, e, n| unsafe {
            ffi::leptris_xml_writer_text(w, bytes.as_ptr() as *const c_char, bytes.len(), e, n)
        })
    }

    /// Write a raw fragment: bytes appended verbatim with no escaping
    /// (the serializer's disable-output-escaping / raw-text lane).
    /// Counts as text content for the mixed-content layout.
    pub fn raw<B: AsRef<[u8]>>(&mut self, bytes: B) -> Result<()> {
        let bytes = bytes.as_ref();
        self.call(|w, e, n| unsafe {
            ffi::leptris_xml_writer_raw(w, bytes.as_ptr() as *const c_char, bytes.len(), e, n)
        })
    }

    /// Write a CDATA section node: `<![CDATA[…]]>`, splitting `]]>`
    /// into `]]]]><![CDATA[>` like the DOM serializer.
    pub fn cdata(&mut self, data: &str) -> Result<()> {
        let bytes = data.as_bytes();
        self.call(|w, e, n| unsafe {
            ffi::leptris_xml_writer_cdata(w, bytes.as_ptr() as *const c_char, bytes.len(), e, n)
        })
    }

    /// Write a comment node: `<!--data-->` (content not escaped; the
    /// caller must not pass `--` inside). Non-mixed pretty parents put
    /// the comment on its own indented line.
    pub fn comment(&mut self, data: &str) -> Result<()> {
        let bytes = data.as_bytes();
        self.call(|w, e, n| unsafe {
            ffi::leptris_xml_writer_comment(w, bytes.as_ptr() as *const c_char, bytes.len(), e, n)
        })
    }

    /// Write a processing instruction: `<?target data?>` (`<?target?>`
    /// when `data` is `None`/empty). Non-mixed pretty parents put the
    /// PI on its own indented line.
    pub fn pi(&mut self, target: &str, data: Option<&str>) -> Result<()> {
        let t = Arg::new(target)?;
        let d = arg_opt(data)?;
        self.call(|w, e, n| unsafe {
            ffi::leptris_xml_writer_pi(w, t.ptr(), ptr_opt(&d), e, n)
        })
    }

    /// Push buffered output to the sink. Returns [`Error::Io`] when the
    /// sink failed (the error is sticky on the engine writer).
    pub fn flush(&mut self) -> Result<()> {
        let r = self.call(|w, e, n| unsafe { ffi::leptris_xml_writer_flush(w, e, n) });
        if r.is_ok() && !self.state.is_null() && unsafe { (*self.state).error.is_some() } {
            return Err(Error::Io);
        }
        r
    }

    /// Flush, free the engine writer and return the sink.
    pub fn finish(mut self) -> Result<W> {
        let flushed = self.flush();
        unsafe { ffi::leptris_xml_writer_free(self.raw) };
        self.raw = std::ptr::null_mut();
        let state = unsafe { Box::from_raw(self.state) };
        self.state = std::ptr::null_mut();
        let SinkState { sink, error } = *state;
        match flushed {
            Ok(()) => {
                if error.is_some() {
                    Err(Error::Io)
                } else {
                    Ok(sink)
                }
            }
            Err(e) => Err(e),
        }
    }
}

impl<W: io::Write> Drop for XmlWriter<W> {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // Flushes any buffered bytes to the sink (best effort).
            unsafe { ffi::leptris_xml_writer_free(self.raw) };
            self.raw = std::ptr::null_mut();
        }
        if !self.state.is_null() {
            unsafe { drop(Box::from_raw(self.state)) };
            self.state = std::ptr::null_mut();
        }
    }
}

/// Buffer conveniences: a writer collecting into an in-memory `Vec<u8>`
/// (or `String`).
impl XmlWriter<Vec<u8>> {
    /// Create a writer that buffers output in memory.
    pub fn with_buffer(options: &XmlWriterOptions) -> Result<XmlWriter<Vec<u8>>> {
        XmlWriter::new(Vec::new(), options)
    }

    /// Flush and return the collected bytes.
    pub fn into_bytes(self) -> Result<Vec<u8>> {
        self.finish()
    }

    /// Flush and return the collected output as a `String`.
    pub fn into_string(self) -> Result<String> {
        let bytes = self.finish()?;
        String::from_utf8(bytes).map_err(|_| Error::InvalidArg)
    }
}
