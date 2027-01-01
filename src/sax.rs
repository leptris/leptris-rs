//! Event-driven XML parsing with closures — a Rust-flavored veneer
//! over the engine's one-shot `leptris_sax_parse` and incremental
//! chunk-feed `leptris_sax_parser_*` API.
//!
//! [`Handler`] holds optional callbacks. [`parse`] parses a whole
//! document in one call; [`SaxParser`] accepts arbitrary chunks and
//! emits events as each chunk is fed, carrying tokens (element and
//! attribute names, attribute values, references, comments, CDATA, PIs
//! and multi-byte UTF-8 sequences inside text) across chunk boundaries.
//!
//! Element and attribute names arrive as QNames as written. Namespace
//! declarations arrive through `start_prefix_mapping` (before the
//! declaring element's `start_element`) and `end_prefix_mapping` (after
//! its `end_element`), so a consumer resolves prefixes against the
//! active mapping scope.
//!
//! ```
//! use leptris::sax::{Handler, SaxParser};
//! use std::cell::RefCell;
//! use std::rc::Rc;
//!
//! let text = Rc::new(RefCell::new(String::new()));
//! let names = Rc::new(RefCell::new(Vec::new()));
//!
//! let t = Rc::clone(&text);
//! let n = Rc::clone(&names);
//! let mut parser = SaxParser::new(Handler {
//!     start_element: Some(Box::new(move |name, attrs| {
//!         n.borrow_mut().push(format!("{name} {}", attrs.len()));
//!     })),
//!     characters: Some(Box::new(move |chunk| t.borrow_mut().push_str(chunk))),
//!     ..Default::default()
//! })
//! .expect("create parser");
//!
//! // Chunk boundaries may fall inside tags and UTF-8 sequences.
//! parser.feed(b"<root><it").unwrap();
//! parser.feed(b"em lang=\"en\">caf\xC3").unwrap();
//! parser.feed(b"\xA9</item></root>").unwrap();
//! parser.finish().unwrap();
//!
//! assert_eq!(*names.borrow(), vec!["root 0", "item 1"]);
//! assert_eq!(*text.borrow(), "café");
//! ```

use super::ffi;
use super::ParseError;
use std::cell::RefCell;
use std::ffi::CStr;
use std::os::raw::{c_char, c_int};
use std::panic::AssertUnwindSafe;

/// A SAX start/end-document callback.
pub type DocumentCallback<'a> = Box<dyn FnMut() + 'a>;
/// A SAX start-element callback: local name and the element's
/// attributes as `(name, value)` pairs.
pub type StartElementCallback<'a> = Box<dyn FnMut(&str, &[(String, String)]) + 'a>;
/// A SAX callback receiving one string: end element, characters,
/// comment, CDATA and end prefix mapping.
pub type StrCallback<'a> = Box<dyn FnMut(&str) + 'a>;
/// A SAX callback receiving two strings: processing instruction
/// (target, data) and start prefix mapping (prefix, uri).
pub type StrPairCallback<'a> = Box<dyn FnMut(&str, &str) + 'a>;
/// The SAX error callback: message, line and column.
pub type ErrorCallback<'a> = Box<dyn FnMut(&str, i32, i32) + 'a>;

/// Callbacks for SAX events; every field is optional. The
/// lifetime lets closures borrow local state for the duration of
/// the parse.
#[derive(Default)]
pub struct Handler<'a> {
    pub start_document: Option<DocumentCallback<'a>>,
    pub end_document: Option<DocumentCallback<'a>>,
    pub start_element: Option<StartElementCallback<'a>>,
    pub end_element: Option<StrCallback<'a>>,
    pub characters: Option<StrCallback<'a>>,
    pub comment: Option<StrCallback<'a>>,
    pub cdata: Option<StrCallback<'a>>,
    pub processing_instruction: Option<StrPairCallback<'a>>,
    pub start_prefix_mapping: Option<StrPairCallback<'a>>,
    pub end_prefix_mapping: Option<StrCallback<'a>>,
    pub error: Option<ErrorCallback<'a>>,
}

thread_local! {
    static LAST_SAX_ERROR: RefCell<Option<ParseError>> = const { RefCell::new(None) };
}

fn set_last_error(error: Option<ParseError>) {
    LAST_SAX_ERROR.with(|slot| *slot.borrow_mut() = error);
}

/// Details of the most recent failed incremental SAX parse on this
/// thread, or `None` after the most recent feed succeeded.
///
/// Malformed input records the engine diagnostic (message, 1-based
/// line and column). A handler-callback panic records
/// `"handler callback panicked: <payload>"` with `line = 0`,
/// `column = 0`. Both surface as `Err(Error::Parse)` from
/// [`SaxParser`] operations.
pub fn last_error() -> Option<ParseError> {
    LAST_SAX_ERROR.with(|slot| slot.borrow().clone())
}

fn s<'a>(p: *const c_char) -> &'a str {
    if p.is_null() {
        ""
    } else {
        unsafe { CStr::from_ptr(p).to_str().unwrap_or("") }
    }
}

/// Decode a NUL-terminated engine string that may contain bytes outside
/// UTF-8 (attribute names/values use the same lossy rule as the
/// one-shot wrappers).
fn lossy_cstr(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else if let Some(text) = payload.downcast_ref::<&'static str>() {
        (*text).to_string()
    } else {
        "non-string panic payload".to_string()
    }
}

/// Per-parser state shared with the C trampolines: the user's handler,
/// the partial UTF-8 tail of the last `characters` callback, the first
/// caught callback panic, the engine's parse diagnostic and the C
/// handler table itself.
struct ParserCtx<'a> {
    handler: Handler<'a>,
    pending_text: Vec<u8>,
    panicked: Option<String>,
    engine_error: Option<ParseError>,
    c_handler: ffi::LeptrisSAXHandler,
}

impl<'a> ParserCtx<'a> {
    /// Invoke user callback code with unwinding contained: a panic is
    /// stored (first one wins) so it can be surfaced as an `Error`
    /// after the engine call returns; later events are suppressed.
    fn call<F>(&mut self, f: F)
    where
        F: FnOnce(&mut Handler<'a>),
    {
        if self.panicked.is_some() {
            return;
        }
        let handler = &mut self.handler;
        if let Err(payload) = std::panic::catch_unwind(AssertUnwindSafe(|| f(handler))) {
            self.panicked = Some(panic_message(payload));
        }
    }

    /// Emit the held partial UTF-8 tail lossily. Called before any
    /// non-characters event and at the end of the parse, so pending
    /// bytes never cross an event boundary.
    fn flush_pending_text(&mut self) {
        if self.pending_text.is_empty() || self.panicked.is_some() {
            return;
        }
        let bytes = std::mem::take(&mut self.pending_text);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        self.call(|h| {
            if let Some(f) = h.characters.as_mut() {
                f(&text);
            }
        });
    }

    /// Feed one `characters` callback's bytes. The engine scans text in
    /// raw byte spans and does not hold back an incomplete UTF-8
    /// sequence at a chunk boundary, so a sequence can arrive in two
    /// callbacks; the trailing incomplete bytes wait in `pending_text`
    /// and are joined with the next callback. Complete invalid
    /// sequences become U+FFFD, matching `from_utf8_lossy` on the
    /// engine's byte stream.
    fn feed_text(&mut self, bytes: &[u8]) {
        if bytes.is_empty() || self.panicked.is_some() {
            return;
        }
        if self.pending_text.is_empty() {
            if let Ok(text) = std::str::from_utf8(bytes) {
                self.call(|h| {
                    if let Some(f) = h.characters.as_mut() {
                        f(text);
                    }
                });
                return;
            }
        }
        self.pending_text.extend_from_slice(bytes);
        let mut out = String::new();
        loop {
            let (valid, err_len, complete) = match std::str::from_utf8(&self.pending_text) {
                Ok(text) => (text.len(), None, true),
                Err(e) => (e.valid_up_to(), e.error_len(), false),
            };
            if valid > 0 {
                out.push_str(
                    std::str::from_utf8(&self.pending_text[..valid])
                        .expect("prefix validated by from_utf8"),
                );
                self.pending_text.drain(..valid);
            }
            if complete {
                break;
            }
            match err_len {
                Some(n) => {
                    out.push('\u{FFFD}');
                    self.pending_text.drain(..n);
                }
                // Incomplete trailing sequence: wait for the next bytes.
                None => break,
            }
        }
        if !out.is_empty() {
            self.call(|h| {
                if let Some(f) = h.characters.as_mut() {
                    f(&out);
                }
            });
        }
    }
}

unsafe fn ctx_of<'h>(data: *mut core::ffi::c_void) -> Option<&'h mut ParserCtx<'h>> {
    if data.is_null() {
        None
    } else {
        Some(&mut *(data as *mut ParserCtx<'h>))
    }
}

unsafe extern "C" fn tr_start_document(data: *mut core::ffi::c_void) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    c.call(|h| {
        if let Some(f) = h.start_document.as_mut() {
            f();
        }
    });
}

unsafe extern "C" fn tr_end_document(data: *mut core::ffi::c_void) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    c.call(|h| {
        if let Some(f) = h.end_document.as_mut() {
            f();
        }
    });
}

unsafe extern "C" fn tr_start_element(
    data: *mut core::ffi::c_void,
    name: *const c_char,
    attrs: *const *const c_char,
) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    if c.panicked.is_some() {
        return;
    }
    let name = s(name);
    let mut pairs: Vec<(String, String)> = Vec::new();
    if !attrs.is_null() {
        let mut p = attrs;
        while !(*p).is_null() {
            pairs.push((lossy_cstr(*p), lossy_cstr(*p.add(1))));
            p = p.add(2);
        }
    }
    c.call(|h| {
        if let Some(f) = h.start_element.as_mut() {
            f(name, &pairs);
        }
    });
}

unsafe extern "C" fn tr_end_element(data: *mut core::ffi::c_void, name: *const c_char) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    if c.panicked.is_some() {
        return;
    }
    let name = s(name);
    c.call(|h| {
        if let Some(f) = h.end_element.as_mut() {
            f(name);
        }
    });
}

unsafe extern "C" fn tr_characters(data: *mut core::ffi::c_void, text: *const c_char, len: usize) {
    let Some(c) = ctx_of(data) else { return };
    if c.panicked.is_some() {
        return;
    }
    let bytes: &[u8] = if len == 0 || text.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(text as *const u8, len)
    };
    c.feed_text(bytes);
}

unsafe extern "C" fn tr_comment(data: *mut core::ffi::c_void, comment: *const c_char) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    if c.panicked.is_some() {
        return;
    }
    let comment = s(comment);
    c.call(|h| {
        if let Some(f) = h.comment.as_mut() {
            f(comment);
        }
    });
}

unsafe extern "C" fn tr_cdata(data: *mut core::ffi::c_void, cdata: *const c_char) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    if c.panicked.is_some() {
        return;
    }
    let cdata = s(cdata);
    c.call(|h| {
        if let Some(f) = h.cdata.as_mut() {
            f(cdata);
        }
    });
}

unsafe extern "C" fn tr_processing_instruction(
    data: *mut core::ffi::c_void,
    target: *const c_char,
    pi_data: *const c_char,
) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    if c.panicked.is_some() {
        return;
    }
    let target = s(target);
    let pi_data = s(pi_data);
    c.call(|h| {
        if let Some(f) = h.processing_instruction.as_mut() {
            f(target, pi_data);
        }
    });
}

unsafe extern "C" fn tr_start_prefix_mapping(
    data: *mut core::ffi::c_void,
    prefix: *const c_char,
    uri: *const c_char,
) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    if c.panicked.is_some() {
        return;
    }
    let prefix = s(prefix);
    let uri = s(uri);
    c.call(|h| {
        if let Some(f) = h.start_prefix_mapping.as_mut() {
            f(prefix, uri);
        }
    });
}

unsafe extern "C" fn tr_end_prefix_mapping(data: *mut core::ffi::c_void, prefix: *const c_char) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    if c.panicked.is_some() {
        return;
    }
    let prefix = s(prefix);
    c.call(|h| {
        if let Some(f) = h.end_prefix_mapping.as_mut() {
            f(prefix);
        }
    });
}

unsafe extern "C" fn tr_error(
    data: *mut core::ffi::c_void,
    message: *const c_char,
    line: c_int,
    column: c_int,
) {
    let Some(c) = ctx_of(data) else { return };
    c.flush_pending_text();
    let message = lossy_cstr(message);
    if c.engine_error.is_none() {
        c.engine_error = Some(ParseError {
            message: message.clone(),
            line,
            column,
        });
    }
    if c.panicked.is_some() {
        return;
    }
    c.call(|h| {
        if let Some(f) = h.error.as_mut() {
            f(&message, line, column);
        }
    });
}

fn build_c_handler(handler: &Handler<'_>) -> ffi::LeptrisSAXHandler {
    macro_rules! cb {
        ($field:ident, $tr:ident) => {
            if handler.$field.is_some() {
                Some($tr)
            } else {
                None
            }
        };
    }
    ffi::LeptrisSAXHandler {
        start_document: cb!(start_document, tr_start_document),
        end_document: cb!(end_document, tr_end_document),
        start_element: cb!(start_element, tr_start_element),
        end_element: cb!(end_element, tr_end_element),
        characters: cb!(characters, tr_characters),
        comment: cb!(comment, tr_comment),
        cdata: cb!(cdata, tr_cdata),
        processing_instruction: cb!(processing_instruction, tr_processing_instruction),
        start_prefix_mapping: cb!(start_prefix_mapping, tr_start_prefix_mapping),
        end_prefix_mapping: cb!(end_prefix_mapping, tr_end_prefix_mapping),
        // Always installed: records the diagnostic for `last_error()`
        // even when the caller did not ask for an error callback.
        error: Some(tr_error),
    }
}

/// Incremental chunk-feed SAX parser.
///
/// Owns the [`Handler`] and the engine's streaming state machine.
/// Feed document bytes in arbitrary chunks with [`feed`](Self::feed)
/// and finish with [`feed_final`](Self::feed_final) or
/// [`finish`](Self::finish); dropping the parser cancels an unfinished
/// parse (the engine parser is freed by `Drop`).
///
/// Events fire as soon as the bytes that complete them arrive. A token
/// split across chunk boundaries — an element or attribute name, an
/// attribute value, an entity or character reference, a comment, a
/// CDATA section, a processing instruction, a DOCTYPE or a multi-byte
/// UTF-8 sequence inside text — is carried by the engine (and, for a
/// split UTF-8 sequence, by this wrapper) until it completes. Text
/// events may still be split at chunk boundaries by the engine's SAX
/// contract: concatenate every `characters` callback between a start
/// and end element to obtain the complete text.
///
/// Handler callbacks are panic-safe. A panic is caught before it can
/// cross the C boundary, later events are suppressed, and the current
/// and subsequent operations return `Err(Error::Parse)`; the panic
/// payload is available from [`last_error`]. Malformed input returns
/// `Err(Error::Parse)` too, with the engine diagnostic (message,
/// line, column) delivered to the `error` callback and [`last_error`].
pub struct SaxParser<'a> {
    raw: *mut ffi::LeptrisSAXParser,
    ctx: Box<ParserCtx<'a>>,
    started: bool,
    finished: bool,
    failed: Option<super::Error>,
}

impl<'a> SaxParser<'a> {
    /// Create an incremental parser that emits events into `handler`.
    /// The handler's closures are owned for the parser's lifetime.
    pub fn new(handler: Handler<'a>) -> super::Result<Self> {
        let c_handler = build_c_handler(&handler);
        let mut ctx = Box::new(ParserCtx {
            handler,
            pending_text: Vec::new(),
            panicked: None,
            engine_error: None,
            c_handler,
        });
        let ctx_ptr: *mut ParserCtx<'a> = &mut *ctx;
        let raw = unsafe {
            let raw = ffi::leptris_sax_parser_create(
                &mut (*ctx_ptr).c_handler as *mut ffi::LeptrisSAXHandler,
                ctx_ptr as *mut core::ffi::c_void,
            );
            if raw.is_null() {
                return Err(super::Error::Memory);
            }
            // Streaming is the engine default (TODO 116 Phase B); set it
            // explicitly so an engine build whose default was buffering
            // still emits events as chunks arrive.
            let _ = ffi::leptris_sax_parser_set_streaming(raw, 1);
            raw
        };
        Ok(SaxParser {
            raw,
            ctx,
            started: false,
            finished: false,
            failed: None,
        })
    }

    /// Feed one chunk that is not the final chunk of the document.
    pub fn feed(&mut self, chunk: &[u8]) -> super::Result<()> {
        self.feed_chunk(chunk, false)
    }

    /// Feed the final chunk and finalize the parse. On success the
    /// `end_document` callback has fired. After a final feed the parser
    /// is finished; further feeds return `Err(Error::InvalidArg)`.
    pub fn feed_final(&mut self, chunk: &[u8]) -> super::Result<()> {
        self.feed_chunk(chunk, true)
    }

    /// Feed one chunk with an explicit `is_final` flag.
    ///
    /// A truncated document is only reported as an error when
    /// `is_final` is `true`; feeding non-final chunks never requires
    /// the document to be complete yet. After a parse error the error
    /// is sticky: later calls return `Err(Error::Parse)` without
    /// feeding the engine again.
    pub fn feed_chunk(&mut self, chunk: &[u8], is_final: bool) -> super::Result<()> {
        if let Some(err) = self.failed {
            return Err(err);
        }
        if self.finished {
            return Err(super::Error::InvalidArg);
        }
        // Never hand the engine a null pointer, even for an empty
        // slice (the C entry point rejects a NULL buffer).
        let ptr = if chunk.is_empty() {
            c"".as_ptr()
        } else {
            chunk.as_ptr() as *const c_char
        };
        // A single final feed of the whole document is the one-shot
        // case the engine has a zero-copy fast path for (the same flag
        // `leptris_sax_parse` sets). Reset it before returning.
        let one_shot = is_final && !self.started;
        if one_shot {
            unsafe { ffi::leptris_sax_parser_set_one_shot(self.raw, 2) };
        }
        let rc = unsafe {
            ffi::leptris_sax_parser_feed(self.raw, ptr, chunk.len(), i32::from(is_final))
        };
        if one_shot {
            unsafe { ffi::leptris_sax_parser_set_one_shot(self.raw, 0) };
        }
        self.started = true;
        if is_final || rc != 0 {
            // Drain a held partial UTF-8 tail: on the final chunk it can
            // never complete, and after an error no more text follows.
            self.ctx.flush_pending_text();
        }
        if let Some(message) = self.ctx.panicked.take() {
            let error = ParseError {
                message: format!("handler callback panicked: {message}"),
                line: 0,
                column: 0,
            };
            set_last_error(Some(error));
            self.failed = Some(super::Error::Parse);
            return Err(super::Error::Parse);
        }
        let engine_error = self.ctx.engine_error.take();
        if rc != 0 || engine_error.is_some() {
            let error = engine_error.unwrap_or_else(|| ParseError {
                message: format!("sax parser failed (status {rc})"),
                line: 0,
                column: 0,
            });
            set_last_error(Some(error));
            self.failed = Some(super::Error::Parse);
            return Err(super::Error::Parse);
        }
        if is_final {
            self.finished = true;
        }
        set_last_error(None);
        Ok(())
    }

    /// Signal end of input by feeding an empty final chunk (equivalent
    /// to consuming the parser with `feed_final(&[])`). Returns
    /// `Err(Error::Parse)` if the document is truncated or malformed.
    /// Dropping the parser without calling `finish` cancels the parse
    /// without an error.
    ///
    /// A stream that never fed a byte still produces `start_document`
    /// and `end_document` with no element events (the engine's
    /// chunk-feed state machine does not require a root; check that a
    /// `start_element` fired if the document must be non-empty).
    pub fn finish(mut self) -> super::Result<()> {
        self.feed_chunk(&[], true)
    }

    /// Drive the parser from `reader` in bounded chunks of `chunk_size`
    /// bytes until EOF, then finalize. Consumes the parser; a reader
    /// failure surfaces as `Err(Error::Io)`.
    pub fn feed_reader<R: std::io::Read>(
        mut self,
        mut reader: R,
        chunk_size: usize,
    ) -> super::Result<()> {
        if chunk_size == 0 {
            return Err(super::Error::InvalidArg);
        }
        let mut buf = vec![0u8; chunk_size];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => return self.feed_chunk(&[], true),
                Ok(n) => self.feed(&buf[..n])?,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(super::Error::Io),
            }
        }
    }

    fn free_raw(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: `raw` came from `leptris_sax_parser_create` and is
            // freed exactly once; the engine is done with the handler
            // context before the `Box<ParserCtx>` field drops.
            unsafe { ffi::leptris_sax_parser_free(self.raw) };
            self.raw = std::ptr::null_mut();
        }
    }

    fn take_handler(mut self) -> Handler<'a> {
        self.free_raw();
        std::mem::take(&mut self.ctx.handler)
    }
}

impl Drop for SaxParser<'_> {
    fn drop(&mut self) {
        self.free_raw();
    }
}

/// Parse `xml` with the given callbacks. Returns `Err(Error::Parse)`
/// on a parse failure (the `error` callback, when set, also fires) or
/// when a callback panics (caught; diagnostic in [`last_error`]).
/// Empty input is rejected, matching the one-shot engine entry point.
pub fn parse(xml: &[u8], handler: &mut Handler<'_>) -> super::Result<()> {
    if xml.is_empty() {
        set_last_error(Some(ParseError {
            message: "empty XML input".to_string(),
            line: 0,
            column: 0,
        }));
        return Err(super::Error::Parse);
    }
    let owned = std::mem::take(handler);
    let mut parser = SaxParser::new(owned)?;
    let result = parser.feed_chunk(xml, true);
    *handler = parser.take_handler();
    result
}
