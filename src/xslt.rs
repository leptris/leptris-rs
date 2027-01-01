//! XSLT transformation — the engine's `leptris_xslt_*` face.
//!
//! A stylesheet compiles ONCE into an immutable instruction forest
//! (patterns to XPath ASTs, `select`/`test` expressions through the
//! compiled-XPath path) and then applies to any number of documents
//! with no re-parsing. [`Stylesheet::apply`] returns the result tree
//! as an owning [`Document`]; the `apply_string` pair keeps top-level
//! text nodes and result fragments that the tree API would flatten.
//!
//! The processor serves XSLT 1.0 through 3.0 through this one face —
//! it dispatches on the stylesheet root's `version` attribute — so
//! [`crate::xslt30`] re-exports the same type for hosts that name the
//! 3.0 lane explicitly.
//!
//! ```no_run
//! use leptris::xslt::Stylesheet;
//! use leptris::Document;
//!
//! let style = Stylesheet::compile(br#"<xsl:stylesheet
//!   xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
//!   <xsl:template match="/"><out><xsl:value-of select="count(//item)"/></out></xsl:template>
//! </xsl:stylesheet>"#).unwrap();
//!
//! let doc = Document::parse(b"<r><item/><item/></r>").unwrap();
//! let result = style.apply(&doc).unwrap();
//! assert_eq!(result.root().unwrap().name(), "out");
//! assert_eq!(result.root().unwrap().text(), Some("2"));
//! ```

use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::marker::PhantomData;
use std::os::raw::{c_char, c_int, c_uint, c_void};
use std::path::Path;

use crate::{ffi, Document, Error, NodeKind, Result};

/// A compiled XSLT stylesheet (any version the processor serves:
/// 1.0 through 3.0). Owns the engine handle; freed on drop.
pub struct Stylesheet {
    raw: *mut ffi::LeptrisXslt,
}

impl Stylesheet {
    /// Compile a stylesheet from XML text (UTF-8). A syntax error —
    /// including a misplaced construct the processor rejects — is
    /// `Err(Error::Xpath)`, the same class the ruby binding raises for
    /// a stylesheet that will not compile.
    pub fn compile(xsl: &[u8]) -> Result<Stylesheet> {
        let raw = unsafe { ffi::leptris_xslt_parse(xsl.as_ptr() as *const c_char, xsl.len()) };
        if raw.is_null() {
            return Err(Error::Xpath);
        }
        Ok(Stylesheet { raw })
    }

    /// Compile a stylesheet from a file path. Also resolves §2.7
    /// embedded stylesheets (an `xml-stylesheet` PI with an
    /// `href="#id"` fragment) when the file's root is not itself a
    /// stylesheet.
    pub fn compile_file(path: &str) -> Result<Stylesheet> {
        let c_path = CString::new(path).map_err(|_| Error::InvalidArg)?;
        let raw = unsafe { ffi::leptris_xslt_parse_file(c_path.as_ptr()) };
        if raw.is_null() {
            return Err(Error::Xpath);
        }
        Ok(Stylesheet { raw })
    }

    /// Apply the stylesheet to `doc` (which is not modified) and
    /// return the result tree as an owning [`Document`] — query it
    /// with `xpath` / serialize it like any other tree.
    pub fn apply(&self, doc: &Document) -> Result<Document> {
        let raw = unsafe { ffi::leptris_xslt_apply(self.raw, doc.raw) };
        if raw.is_null() {
            return Err(Error::Xpath);
        }
        Ok(Document { raw })
    }

    /// [`Stylesheet::apply`] with caller-supplied top-level
    /// `xsl:param` overrides (XSLT §11.4): a caller value replaces
    /// the declared default, unspecified params keep theirs.
    ///
    /// Each value is an XPath EXPRESSION evaluated with the source
    /// document node as context — the libxslt/nokogiri convention
    /// callers know: `"7 * 6"` binds 42, `"'text'"` binds the string.
    /// A value expression that fails to compile fails the transform.
    pub fn apply_with_params(&self, doc: &Document, params: &[(&str, &str)]) -> Result<Document> {
        let flat = Params::new(params)?;
        let raw = unsafe {
            ffi::leptris_xslt_apply_params(self.raw, doc.raw, flat.as_ptr(), params.len())
        };
        if raw.is_null() {
            return Err(Error::Xpath);
        }
        Ok(Document { raw })
    }

    /// Apply and serialize in one call: keeps top-level text nodes
    /// and result fragments that the tree API would flatten.
    pub fn apply_string(&self, doc: &Document) -> Result<String> {
        let raw = unsafe { ffi::leptris_xslt_apply_string(self.raw, doc.raw) };
        take_string(raw)
    }

    /// [`Stylesheet::apply_string`] with top-level param overrides
    /// (same convention as [`Stylesheet::apply_with_params`]).
    pub fn apply_string_with_params(
        &self,
        doc: &Document,
        params: &[(&str, &str)],
    ) -> Result<String> {
        let flat = Params::new(params)?;
        let raw = unsafe {
            ffi::leptris_xslt_apply_string_params(self.raw, doc.raw, flat.as_ptr(), params.len())
        };
        take_string(raw)
    }

    /* ---- Schema-aware XSLT 3.0 (leptris#2685) ---- */

    /// Compile a stylesheet with compile options: `xsl:import-schema`
    /// support, a base URI for relative `schema-location` resolution,
    /// an optional [`SchemaResolver`] callback, and the XSD 1.1
    /// dialect flag. A schema that cannot be retrieved or compiled
    /// fails the compile (`Err(Error::Xpath)`, message via
    /// [`crate::last_parse_error`]).
    pub fn compile_with_options(xsl: &[u8], opts: &CompileOptions<'_>) -> Result<Stylesheet> {
        let c_base_uri = opts
            .base_uri
            .map(CString::new)
            .transpose()
            .map_err(|_| Error::InvalidArg)?;
        let ctx = opts.resolver.map(|f| ResolverCtx { f });
        let mut c_opts = ffi::LeptrisXsltCompileOptions {
            struct_size: std::mem::size_of::<ffi::LeptrisXsltCompileOptions>(),
            base_uri: c_base_uri.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            resolve_schema: None,
            schema_user_data: std::ptr::null_mut(),
            flags: if opts.xsd11 {
                ffi::LEPTRIS_XSLT_COMPILE_XSD11
            } else {
                0
            },
        };
        if let Some(ctx) = ctx.as_ref() {
            c_opts.resolve_schema = Some(schema_resolver_trampoline);
            c_opts.schema_user_data = resolver_ctx_ptr(ctx);
        }
        let raw = unsafe {
            ffi::leptris_xslt_parse_ex(xsl.as_ptr() as *const c_char, xsl.len(), &c_opts)
        };
        if raw.is_null() {
            return Err(Error::Xpath);
        }
        Ok(Stylesheet { raw })
    }

    /// [`Stylesheet::compile_with_options`] from a file path (the
    /// file's path is the default base URI when `base_uri` is unset).
    pub fn compile_file_with_options(
        path: &str,
        opts: &CompileOptions<'_>,
    ) -> Result<Stylesheet> {
        let c_path = CString::new(path).map_err(|_| Error::InvalidArg)?;
        let c_base_uri = opts
            .base_uri
            .map(CString::new)
            .transpose()
            .map_err(|_| Error::InvalidArg)?;
        let ctx = opts.resolver.map(|f| ResolverCtx { f });
        let mut c_opts = ffi::LeptrisXsltCompileOptions {
            struct_size: std::mem::size_of::<ffi::LeptrisXsltCompileOptions>(),
            base_uri: c_base_uri.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            resolve_schema: None,
            schema_user_data: std::ptr::null_mut(),
            flags: if opts.xsd11 {
                ffi::LEPTRIS_XSLT_COMPILE_XSD11
            } else {
                0
            },
        };
        if let Some(ctx) = ctx.as_ref() {
            c_opts.resolve_schema = Some(schema_resolver_trampoline);
            c_opts.schema_user_data = resolver_ctx_ptr(ctx);
        }
        let raw = unsafe { ffi::leptris_xslt_parse_file_ex(c_path.as_ptr(), &c_opts) };
        if raw.is_null() {
            return Err(Error::Xpath);
        }
        Ok(Stylesheet { raw })
    }

    /// True when this stylesheet is schema-aware: it imported at least
    /// one schema with `xsl:import-schema` or declared
    /// `xsl:mode typed="yes"`.
    pub fn is_schema_aware(&self) -> bool {
        unsafe { ffi::leptris_xslt_is_schema_aware(self.raw) != 0 }
    }

    /// Validate a source document against the imported schema(s) and
    /// annotate its nodes with the assessed types for the call's
    /// duration (PSVI-lite), in strict mode.
    ///
    /// `Ok(())` when valid, `Err(Error::Parse)` when invalid,
    /// `Err(Error::Unknown(-9))` when the stylesheet imported no
    /// schema (the engine's `LEPTRIS_ERROR_NOT_SUPPORTED`).
    pub fn validate_source(&self, doc: &Document) -> Result<()> {
        self.validate_source_with_mode(doc, ValidationMode::Strict)
    }

    /// [`Stylesheet::validate_source`] with an explicit
    /// [`ValidationMode`] (the v1.10.35 engine records the mode; both
    /// modes run the same imported-schema validation).
    pub fn validate_source_with_mode(&self, doc: &Document, mode: ValidationMode) -> Result<()> {
        let mut errbuf = [0 as c_char; 512];
        let st = unsafe {
            ffi::leptris_xslt_validate_source(
                self.raw,
                doc.raw,
                mode as c_uint,
                errbuf.as_mut_ptr(),
                errbuf.len(),
            )
        };
        if st == ffi::LEPTRIS_OK {
            Ok(())
        } else {
            Err(Error::from_status(st))
        }
    }

    /* ---- Streaming XSLT 3.0 (leptris#2684) ---- */

    /// Static streamability check (XSLT 3.0 §19): run the engine's
    /// grounded-expression checker over every template rule in a mode
    /// declared `streamable="yes"` and over the global variables.
    ///
    /// `Ok(())` when the stylesheet is streamable. A stylesheet with no
    /// `xsl:mode streamable="yes"` declaration always passes this check
    /// (use [`StreamOptions::require_streamable`] to demand one). On a
    /// violated expression the result is `Err(Error::Xpath)` with the
    /// XTSE3430 diagnostic available from [`last_stream_error`].
    ///
    /// The engine runs the same check at compile time, so a stylesheet
    /// [`Stylesheet::compile`] accepted normally passes here; this entry
    /// serves callers that want the explicit verdict and diagnostic.
    pub fn check_streamable(&self) -> Result<()> {
        let mut errbuf = [0 as c_char; 512];
        let st = unsafe {
            ffi::leptris_xslt_check_streamable(self.raw, errbuf.as_mut_ptr(), errbuf.len())
        };
        if st == ffi::LEPTRIS_OK {
            set_stream_error(None);
            return Ok(());
        }
        let err = Error::from_status(st);
        let msg = errbuf_message(&errbuf).unwrap_or_else(|| err.message().to_string());
        set_stream_error(Some(msg));
        Err(err)
    }

    /// Apply the stylesheet in streaming mode (XSLT 3.0 §19) to XML
    /// held in memory and return the serialized result.
    ///
    /// The source is consumed as a pull-parser event stream and the
    /// output is written to a buffered sink. For chunk-by-chunk delivery
    /// use [`Stylesheet::apply_stream_with_sink`]; to stream into an
    /// [`std::io::Write`] use [`Stylesheet::apply_stream_to`]. Only the
    /// streamable instruction set is supported (literal result elements
    /// with AVTs, `xsl:text`/`value-of`/`sequence`, `xsl:if`/`choose`,
    /// grounded `xsl:variable`, `xsl:copy`/`copy-of`, comment/PI,
    /// `xsl:apply-templates`/`xsl:for-each` on child-axis paths,
    /// `xsl:call-template`, `xsl:message`).
    ///
    /// Error mapping: `Error::Parse` for malformed source XML,
    /// `Error::Xpath` for streamability/evaluation errors (XTSE3430 /
    /// XTDE0500), `Error::Io` for output-sink failures, and
    /// `Error::Unknown(-9)` (`LEPTRIS_ERROR_NOT_SUPPORTED`) when the
    /// capture limit is hit. The diagnostic is available from
    /// [`last_stream_error`].
    pub fn apply_stream(&self, xml: &[u8], opts: &StreamOptions) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.apply_stream_to(xml, opts, &mut out)?;
        Ok(out)
    }

    /// [`Stylesheet::apply_stream`] delivering the serialized result to
    /// `sink` as consecutive chunks (sized by
    /// [`StreamOptions::output_chunk`]).
    ///
    /// Returning `Err(e)` from `sink` aborts the transform: the engine
    /// sees a short write and the call returns `e`. A panic in `sink` is
    /// caught and reported as `Err(Error::Io)`.
    pub fn apply_stream_with_sink<F>(&self, xml: &[u8], opts: &StreamOptions, sink: F) -> Result<()>
    where
        F: FnMut(&[u8]) -> Result<()>,
    {
        self.stream_source_with_sink(StreamSource::Memory(xml), opts, sink)
    }

    /// [`Stylesheet::apply_stream`] writing the serialized result to a
    /// [`std::io::Write`] sink. A sink write failure surfaces as
    /// `Err(Error::Io)` (the `io::Error` text is available from
    /// [`last_stream_error`]).
    pub fn apply_stream_to<W: std::io::Write>(
        &self,
        xml: &[u8],
        opts: &StreamOptions,
        w: &mut W,
    ) -> Result<()> {
        self.apply_stream_source_to_writer(StreamSource::Memory(xml), opts, w)
    }

    /// [`Stylesheet::apply_stream`] reading the source XML from `path`
    /// in bounded parser slices.
    pub fn apply_stream_file(&self, path: &Path, opts: &StreamOptions) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.apply_stream_file_to(path, opts, &mut out)?;
        Ok(out)
    }

    /// [`Stylesheet::apply_stream_file`] delivering chunked output to
    /// `sink` (same contract as [`Stylesheet::apply_stream_with_sink`]).
    pub fn apply_stream_file_with_sink<F>(
        &self,
        path: &Path,
        opts: &StreamOptions,
        sink: F,
    ) -> Result<()>
    where
        F: FnMut(&[u8]) -> Result<()>,
    {
        let c_path = path_to_cstring(path)?;
        self.stream_source_with_sink(StreamSource::File(&c_path), opts, sink)
    }

    /// [`Stylesheet::apply_stream_file`] writing the serialized result
    /// to a [`std::io::Write`] sink.
    pub fn apply_stream_file_to<W: std::io::Write>(
        &self,
        path: &Path,
        opts: &StreamOptions,
        w: &mut W,
    ) -> Result<()> {
        let c_path = path_to_cstring(path)?;
        self.apply_stream_source_to_writer(StreamSource::File(&c_path), opts, w)
    }

    fn apply_stream_source_to_writer<W: std::io::Write>(
        &self,
        source: StreamSource<'_>,
        opts: &StreamOptions,
        w: &mut W,
    ) -> Result<()> {
        let mut io_error: Option<std::io::Error> = None;
        let res = self.stream_source_with_sink(source, opts, |chunk| match w.write_all(chunk) {
            Ok(()) => Ok(()),
            Err(e) => {
                io_error = Some(e);
                Err(Error::Io)
            }
        });
        if res.is_err() {
            if let Some(e) = io_error {
                set_stream_error(Some(format!("output sink write failed: {e}")));
            }
        }
        res
    }

    fn stream_source_with_sink<F>(
        &self,
        source: StreamSource<'_>,
        opts: &StreamOptions,
        mut sink: F,
    ) -> Result<()>
    where
        F: FnMut(&[u8]) -> Result<()>,
    {
        let c_opts = opts.to_ffi();
        let mut ctx = SinkCtx {
            sink: &mut sink,
            error: None,
            message: None,
        };
        let out = ffi::LeptrisXsltOutputStream {
            write: Some(sink_write_trampoline::<F>),
            user_data: (&mut ctx as *mut SinkCtx<'_, F>) as *mut c_void,
        };
        let mut errbuf = [0 as c_char; 512];
        let st = unsafe {
            match source {
                StreamSource::Memory(xml) => ffi::leptris_xslt_apply_stream(
                    self.raw,
                    xml.as_ptr() as *const c_char,
                    xml.len(),
                    &out,
                    &c_opts,
                    errbuf.as_mut_ptr(),
                    errbuf.len(),
                ),
                StreamSource::File(path) => ffi::leptris_xslt_apply_stream_file(
                    self.raw,
                    path.as_ptr(),
                    &out,
                    &c_opts,
                    errbuf.as_mut_ptr(),
                    errbuf.len(),
                ),
            }
        };
        let engine_msg = errbuf_message(&errbuf);
        if let Some(e) = ctx.error {
            /* The sink aborted the transform: keep the sink's error
             * class and message; fall back to the engine diagnostic. */
            let msg = ctx
                .message
                .or(engine_msg)
                .unwrap_or_else(|| e.message().to_string());
            set_stream_error(Some(msg));
            return Err(e);
        }
        if st == ffi::LEPTRIS_OK {
            set_stream_error(None);
            return Ok(());
        }
        let e = Error::from_status(st);
        let msg = engine_msg.unwrap_or_else(|| e.message().to_string());
        set_stream_error(Some(msg));
        Err(e)
    }

    /* ---- Transform-scoped extension functions (leptris#2693) ---- */

    /// Register a per-stylesheet extension function callable from
    /// template selects, XPath predicates, attribute value templates
    /// (`{...}`), `xsl:value-of` and `xsl:if`/`xsl:when` tests.
    ///
    /// Resolution is by expanded name: a prefixed call
    /// `prefix:local(...)` resolves `prefix` through the calling
    /// instruction's in-scope namespace bindings to its URI and
    /// matches `(ns_uri, local_name)`; an unprefixed call matches a
    /// registration with an empty `ns_uri`. The per-stylesheet
    /// registry is consulted BEFORE built-ins (an unprefixed built-in
    /// the VM inlines — `count`, `position`, `concat`, ... — cannot be
    /// shadowed: use a namespace).
    ///
    /// The closure must be `Fn + Send + Sync` (concurrent transforms
    /// of one handle are safe; callbacks must be reentrant — use
    /// [`Stylesheet::register_function_with_state`] for per-transform
    /// state). A registration replaces any earlier registration for
    /// the same `(ns_uri, local_name)`; it is released on
    /// [`Stylesheet::unregister_function`] or when the stylesheet is
    /// dropped.
    ///
    /// ```no_run
    /// use leptris::xslt::{FnReturn, Stylesheet};
    /// use leptris::Document;
    ///
    /// let mut style = Stylesheet::compile(br#"<xsl:stylesheet
    ///   xmlns:xsl="http://www.w3.org/1999/XSL/Transform"
    ///   xmlns:my="urn:my" exclude-result-prefixes="my" version="3.0">
    ///   <xsl:template match="/"><o><xsl:value-of select="my:double(21)"/></o></xsl:template>
    /// </xsl:stylesheet>"#).unwrap();
    /// style.register_function("urn:my", "double", 1, 1, |call| {
    ///     let n = call.arg_number(0).unwrap_or(0.0);
    ///     Ok(FnReturn::Number(n * 2.0))
    /// }).unwrap();
    /// let doc = Document::parse(b"<r/>").unwrap();
    /// assert!(style.apply_string(&doc).unwrap().contains("<o>42</o>"));
    /// ```
    pub fn register_function<F>(
        &mut self,
        ns_uri: &str,
        local_name: &str,
        min_args: i32,
        max_args: i32,
        callback: F,
    ) -> Result<()>
    where
        F: Fn(&FnCall<'_>) -> FnResult + Send + Sync + 'static,
    {
        let ns = CString::new(ns_uri).map_err(|_| Error::InvalidArg)?;
        let local = CString::new(local_name).map_err(|_| Error::InvalidArg)?;
        let user_data = Box::into_raw(Box::new(callback)) as *mut c_void;
        let hooks = ffi::LeptrisXsltFnHooks {
            struct_size: std::mem::size_of::<ffi::LeptrisXsltFnHooks>(),
            free_user_data: Some(stateless_free::<F>),
            init_state: None,
            free_state: None,
            flags: 0,
        };
        let st = unsafe {
            ffi::leptris_xslt_register_function_ex(
                self.raw,
                ns_ptr(&ns),
                local.as_ptr(),
                min_args as c_int,
                max_args as c_int,
                Some(stateless_trampoline::<F>),
                user_data,
                &hooks,
            )
        };
        if st != ffi::LEPTRIS_OK {
            /* the engine did not take ownership of the closure */
            unsafe { drop(Box::from_raw(user_data as *mut F)) };
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// [`Stylesheet::register_function`] with per-transform state: for
    /// every transform of this stylesheet `init()` creates a fresh
    /// `S`, the callback receives `&mut S` on each call, and the state
    /// is dropped when the transform ends. Concurrent transforms each
    /// get their own state; the callback itself must still be
    /// `Send + Sync` (it is shared across transforms).
    pub fn register_function_with_state<S, I, F>(
        &mut self,
        ns_uri: &str,
        local_name: &str,
        min_args: i32,
        max_args: i32,
        init: I,
        callback: F,
    ) -> Result<()>
    where
        S: 'static,
        I: Fn() -> S + Send + Sync + 'static,
        F: Fn(&FnCall<'_>, &mut S) -> FnResult + Send + Sync + 'static,
    {
        let ns = CString::new(ns_uri).map_err(|_| Error::InvalidArg)?;
        let local = CString::new(local_name).map_err(|_| Error::InvalidArg)?;
        let entry = StateEntry::<S, I, F> {
            init,
            callback,
            _state: PhantomData,
        };
        let user_data = Box::into_raw(Box::new(entry)) as *mut c_void;
        let hooks = ffi::LeptrisXsltFnHooks {
            struct_size: std::mem::size_of::<ffi::LeptrisXsltFnHooks>(),
            free_user_data: Some(state_user_free::<S, I, F>),
            init_state: Some(state_init::<S, I, F>),
            free_state: Some(state_free::<S, I, F>),
            flags: 0,
        };
        let st = unsafe {
            ffi::leptris_xslt_register_function_ex(
                self.raw,
                ns_ptr(&ns),
                local.as_ptr(),
                min_args as c_int,
                max_args as c_int,
                Some(state_trampoline::<S, I, F>),
                user_data,
                &hooks,
            )
        };
        if st != ffi::LEPTRIS_OK {
            /* the engine did not take ownership of the entry */
            unsafe { drop(Box::from_raw(user_data as *mut StateEntry<S, I, F>)) };
            return Err(Error::from_status(st));
        }
        Ok(())
    }

    /// Remove a per-stylesheet extension function registration.
    /// `Err(Error::NotFound)` when no such registration exists.
    pub fn unregister_function(&mut self, ns_uri: &str, local_name: &str) -> Result<()> {
        let ns = CString::new(ns_uri).map_err(|_| Error::InvalidArg)?;
        let local = CString::new(local_name).map_err(|_| Error::InvalidArg)?;
        let st = unsafe {
            ffi::leptris_xslt_unregister_function(self.raw, ns_ptr(&ns), local.as_ptr())
        };
        if st == ffi::LEPTRIS_OK {
            Ok(())
        } else {
            Err(Error::from_status(st))
        }
    }
}

/* ===================================================================
 * Streaming XSLT 3.0 (leptris#2684, engine v1.10.37)
 * =================================================================== */

/// Options for streaming XSLT transforms ([`Stylesheet::apply_stream`],
/// [`Stylesheet::apply_stream_with_sink`], [`Stylesheet::apply_stream_to`],
/// [`Stylesheet::apply_stream_file`], and their `_with_sink`/`_to`
/// siblings).
///
/// Mirrors `LeptrisXsltStreamOptions` in `leptris.h` (leptris#2684).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreamOptions {
    require_streamable: bool,
    output_chunk: Option<usize>,
    capture_limit: Option<usize>,
}

impl StreamOptions {
    /// Default options: no streamable-mode requirement (the engine
    /// decides per mode), engine-default output chunk (64 KiB) and
    /// engine-default capture limit (1 MiB).
    pub fn new() -> StreamOptions {
        StreamOptions::default()
    }

    /// Fail with XTSE3430 (`Error::Xpath`) unless some `xsl:mode`
    /// declares `streamable="yes"`.
    pub fn require_streamable(mut self, require: bool) -> StreamOptions {
        self.require_streamable = require;
        self
    }

    /// Sink flush threshold in bytes; `0` (or unset) selects the engine
    /// default of 64 KiB. Chunks delivered to a sink callback stay
    /// bounded by this threshold plus the emission token that crossed it.
    pub fn output_chunk(mut self, bytes: usize) -> StreamOptions {
        self.output_chunk = if bytes == 0 { None } else { Some(bytes) };
        self
    }

    /// Maximum materialized-subtree bytes for a grounded expression on
    /// a streamed node; `0` (or unset) selects the engine default of
    /// 1 MiB. A transform exceeding it fails with
    /// `LEPTRIS_ERROR_NOT_SUPPORTED` (`Error::Unknown(-9)`).
    pub fn capture_limit(mut self, bytes: usize) -> StreamOptions {
        self.capture_limit = if bytes == 0 { None } else { Some(bytes) };
        self
    }

    fn to_ffi(self) -> ffi::LeptrisXsltStreamOptions {
        ffi::LeptrisXsltStreamOptions {
            struct_size: std::mem::size_of::<ffi::LeptrisXsltStreamOptions>(),
            flags: if self.require_streamable {
                ffi::LEPTRIS_XSLT_STREAM_REQUIRE_STREAMABLE
            } else {
                0
            },
            output_chunk: self.output_chunk.unwrap_or(0),
            capture_limit: self.capture_limit.unwrap_or(0),
        }
    }
}

thread_local! {
    static LAST_STREAM_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Diagnostic text from the most recent failed streaming-XSLT call on
/// this thread — [`Stylesheet::check_streamable`],
/// [`Stylesheet::apply_stream`], [`Stylesheet::apply_stream_with_sink`],
/// [`Stylesheet::apply_stream_to`], [`Stylesheet::apply_stream_file`]
/// and their `_with_sink`/`_to` variants. `None` when the last such call
/// succeeded (or none has run).
///
/// The engine reports streaming diagnostics in a caller-supplied error
/// buffer rather than the thread-local channel
/// [`crate::last_parse_error`] reads, so the binding records them here.
pub fn last_stream_error() -> Option<String> {
    LAST_STREAM_ERROR.with(|slot| slot.borrow().clone())
}

fn set_stream_error(message: Option<String>) {
    LAST_STREAM_ERROR.with(|slot| *slot.borrow_mut() = message);
}

enum StreamSource<'a> {
    Memory(&'a [u8]),
    File(&'a CString),
}

struct SinkCtx<'a, F> {
    sink: &'a mut F,
    error: Option<Error>,
    message: Option<String>,
}

unsafe extern "C" fn sink_write_trampoline<F>(
    user_data: *mut c_void,
    data: *const c_char,
    len: usize,
) -> usize
where
    F: FnMut(&[u8]) -> Result<()>,
{
    if user_data.is_null() {
        return 0;
    }
    let ctx = &mut *(user_data as *mut SinkCtx<'_, F>);
    let bytes: &[u8] = if len == 0 || data.is_null() {
        &[]
    } else {
        std::slice::from_raw_parts(data as *const u8, len)
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (ctx.sink)(bytes))) {
        Ok(Ok(())) => len,
        Ok(Err(e)) => {
            if ctx.error.is_none() {
                ctx.error = Some(e);
            }
            0
        }
        Err(_) => {
            if ctx.error.is_none() {
                ctx.error = Some(Error::Io);
                ctx.message = Some("output sink callback panicked".to_string());
            }
            0
        }
    }
}

fn errbuf_message(buf: &[c_char]) -> Option<String> {
    if buf.is_empty() || buf[0] == 0 {
        return None;
    }
    let s = unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn path_to_cstring(path: &Path) -> Result<CString> {
    let s = match path.to_str() {
        Some(s) => s,
        None => {
            set_stream_error(Some("path is not valid UTF-8".to_string()));
            return Err(Error::InvalidArg);
        }
    };
    CString::new(s).map_err(|_| {
        set_stream_error(Some("path contains an interior NUL byte".to_string()));
        Error::InvalidArg
    })
}

/* ===================================================================
 * Schema-aware compile options (leptris#2685, engine v1.10.35)
 * =================================================================== */

/// Schema resolver for `xsl:import-schema`: receives the
/// `schema-location` attribute value and the stylesheet base URI
/// (`None` when unknown) and returns the schema document bytes, or
/// `None` to fail resolution (the compile then fails with XTSE0215).
pub type SchemaResolver<'a> = dyn Fn(&str, Option<&str>) -> Option<Vec<u8>> + 'a;

/// Compile options for [`Stylesheet::compile_with_options`] and
/// [`Stylesheet::compile_file_with_options`] (schema-aware XSLT 3.0).
#[derive(Default)]
pub struct CompileOptions<'a> {
    base_uri: Option<&'a str>,
    xsd11: bool,
    resolver: Option<&'a SchemaResolver<'a>>,
}

impl<'a> CompileOptions<'a> {
    /// Default options: no base URI, no resolver, XSD 1.0 dialect.
    pub fn new() -> CompileOptions<'a> {
        CompileOptions::default()
    }

    /// Base URI for relative `schema-location` resolution.
    pub fn base_uri(mut self, base_uri: &'a str) -> CompileOptions<'a> {
        self.base_uri = Some(base_uri);
        self
    }

    /// Compile imported schemas with the XSD 1.1 dialect (flag bit0).
    pub fn xsd11(mut self, enabled: bool) -> CompileOptions<'a> {
        self.xsd11 = enabled;
        self
    }

    /// Supply a schema resolver callback for `xsl:import-schema`
    /// (consulted for every `schema-location`; without a resolver the
    /// engine reads `file:`/filesystem locations relative to the base
    /// URI).
    pub fn schema_resolver(mut self, resolver: &'a SchemaResolver<'a>) -> CompileOptions<'a> {
        self.resolver = Some(resolver);
        self
    }
}

/// Validation mode for [`Stylesheet::validate_source_with_mode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum ValidationMode {
    /// Source must be valid against the imported schema(s) (mode 0).
    Strict = 0,
    /// Untyped nodes are allowed (mode 1).
    Lax = 1,
}

struct ResolverCtx<'a> {
    f: &'a SchemaResolver<'a>,
}

fn resolver_ctx_ptr(ctx: &ResolverCtx<'_>) -> *mut c_void {
    ctx as *const ResolverCtx<'_> as *mut c_void
}

/// C trampoline for the Rust schema resolver closure. The engine frees
/// the returned buffer with `free()`, so it is allocated through
/// `leptris_alloc_buffer` (the engine's own heap).
unsafe extern "C" fn schema_resolver_trampoline(
    user_data: *mut c_void,
    location: *const c_char,
    base_uri: *const c_char,
    out_bytes: *mut *mut c_char,
    out_len: *mut usize,
) -> c_int {
    if user_data.is_null() || out_bytes.is_null() || out_len.is_null() {
        return 0;
    }
    *out_bytes = std::ptr::null_mut();
    *out_len = 0;
    let ctx: &ResolverCtx<'_> = &*(user_data as *const ResolverCtx<'_>);
    let loc = match cstr_str(location) {
        Some(s) => s,
        None => return 0,
    };
    let base = if base_uri.is_null() {
        None
    } else {
        cstr_str(base_uri)
    };
    let bytes = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        (ctx.f)(loc, base)
    })) {
        Ok(Some(b)) if !b.is_empty() => b,
        _ => return 0,
    };
    let buf = ffi::leptris_alloc_buffer(bytes.len());
    if buf.is_null() {
        return 0;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, bytes.len());
    *out_bytes = buf;
    *out_len = bytes.len();
    1
}

/* ===================================================================
 * Transform-scoped extension functions (leptris#2693, engine v1.10.35)
 * =================================================================== */

/// The argument kind reported by [`FnCall::arg_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FnArgKind {
    /// String / untyped atomic value.
    String,
    /// XPath number (double).
    Number,
    /// XPath boolean.
    Boolean,
    /// XPath node-set.
    NodeSet,
    /// XPath 2.0+/3.1 sequence value.
    Sequence,
    /// Map / array / opaque carrier.
    Other,
}

/// A borrowed node handle passed to an extension function: a node-set
/// argument member, the focus's context item, or the XSLT `current()`
/// node.
///
/// Valid for the transform in flight (borrowed from the engine, source
/// or result document) — do not retain it beyond the callback.
/// `NodeHandle` is `Copy` and compares by handle identity.
#[derive(Clone, Copy)]
pub struct NodeHandle {
    raw: ffi::LeptrisNodeRef,
}

impl PartialEq for NodeHandle {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.raw, other.raw)
    }
}

impl Eq for NodeHandle {}

impl std::fmt::Debug for NodeHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeHandle")
            .field("kind", &self.kind())
            .field("name", &self.name())
            .finish()
    }
}

impl NodeHandle {
    fn wrap(raw: ffi::LeptrisNodeRef) -> Option<NodeHandle> {
        if raw.is_null() {
            None
        } else {
            Some(NodeHandle { raw })
        }
    }

    /// The node's kind.
    pub fn kind(&self) -> NodeKind {
        match unsafe { ffi::leptris_node_get_type(self.raw) } {
            ffi::LEPTRIS_NODE_TYPE_ELEMENT => NodeKind::Element,
            ffi::LEPTRIS_NODE_TYPE_TEXT => NodeKind::Text,
            ffi::LEPTRIS_NODE_TYPE_COMMENT => NodeKind::Comment,
            ffi::LEPTRIS_NODE_TYPE_CDATA => NodeKind::CData,
            ffi::LEPTRIS_NODE_TYPE_PI => NodeKind::Pi,
            ffi::LEPTRIS_NODE_TYPE_DOCTYPE => NodeKind::DocType,
            ffi::LEPTRIS_NODE_TYPE_ATTRIBUTE => NodeKind::Attribute,
            _ => NodeKind::Other,
        }
    }

    /// The element name, attribute name, or PI target; `None` for
    /// other kinds.
    pub fn name(&self) -> Option<&str> {
        unsafe {
            let p: *const c_char = match self.kind() {
                NodeKind::Element => {
                    ffi::leptris_element_name(self.raw as *mut ffi::LeptrisElement)
                }
                NodeKind::Attribute => {
                    ffi::leptris_attribute_get_name(self.raw as *mut ffi::LeptrisAttribute)
                }
                NodeKind::Pi => ffi::leptris_pi_node_get_target(self.raw),
                _ => return None,
            };
            cstr_str(p)
        }
    }

    /// The string value: an element's concatenated text, a text /
    /// CDATA / comment node's content, a PI's data, or an attribute's
    /// value (borrowed; valid for the transform).
    pub fn text(&self) -> Option<&str> {
        unsafe {
            let p: *const c_char = match self.kind() {
                NodeKind::Element => {
                    ffi::leptris_element_text(self.raw as *mut ffi::LeptrisElement)
                }
                NodeKind::Text => ffi::leptris_text_node_get_content(self.raw) as *const c_char,
                NodeKind::Comment => ffi::leptris_comment_node_get_content(self.raw),
                NodeKind::CData => ffi::leptris_cdata_node_get_content(self.raw),
                NodeKind::Pi => ffi::leptris_pi_node_get_data(self.raw),
                NodeKind::Attribute => {
                    let parent = ffi::leptris_node_parent(self.raw);
                    if parent.is_null() {
                        return None;
                    }
                    ffi::leptris_attribute_get_value(
                        parent,
                        self.raw as *mut ffi::LeptrisAttribute,
                    )
                }
                _ => return None,
            };
            cstr_str(p)
        }
    }
}

/// The result an extension function returns (the `Ok` half of
/// [`FnResult`]).
#[derive(Debug, Clone, PartialEq)]
pub enum FnReturn {
    /// Leave the result unset: the engine answers an empty string
    /// (also the outcome after imperative [`FnCall::return_string`] /
    /// [`FnCall::return_number`] / ... helpers — returning `Empty`
    /// never overwrites what was set in place).
    Empty,
    /// String result.
    String(String),
    /// XPath number result.
    Number(f64),
    /// XPath boolean result.
    Boolean(bool),
    /// Node-set result of borrowed node handles (from the call's
    /// arguments or focus); the engine copies the pointer array.
    Nodes(Vec<NodeHandle>),
}

impl FnReturn {
    /// A string result.
    pub fn string<S: Into<String>>(value: S) -> FnReturn {
        FnReturn::String(value.into())
    }

    /// A number result.
    pub fn number(value: f64) -> FnReturn {
        FnReturn::Number(value)
    }

    /// A boolean result.
    pub fn boolean(value: bool) -> FnReturn {
        FnReturn::Boolean(value)
    }

    /// A node-set result.
    pub fn nodes(nodes: Vec<NodeHandle>) -> FnReturn {
        FnReturn::Nodes(nodes)
    }

    /// The empty result (an empty string).
    pub fn empty() -> FnReturn {
        FnReturn::Empty
    }
}

/// Error returned by an extension function: recorded on the XPath
/// error channel and aborts the transform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnError {
    /// Error code (e.g. `"FOER0000"`); empty = none.
    pub code: String,
    /// Human-readable message.
    pub message: String,
}

impl FnError {
    /// An error with an error code and a message.
    pub fn new<C: Into<String>, M: Into<String>>(code: C, message: M) -> FnError {
        FnError {
            code: code.into(),
            message: message.into(),
        }
    }

    /// An error with a message and no code.
    pub fn message<M: Into<String>>(message: M) -> FnError {
        FnError {
            code: String::new(),
            message: message.into(),
        }
    }
}

/// The result of an extension function callback: `Ok(value)` sets the
/// result, `Err(error)` aborts the transform with the recorded message.
pub type FnResult = std::result::Result<FnReturn, FnError>;

/// The per-invocation call view handed to an extension-function
/// callback: typed arguments, the XPath focus, the calling
/// instruction's namespace bindings, and imperative result setters.
///
/// Valid only for the duration of the callback; borrows returned by
/// the accessors never outlive it.
pub struct FnCall<'a> {
    raw: ffi::LeptrisXsltFnCall,
    _mark: PhantomData<&'a ()>,
}

impl<'a> FnCall<'a> {
    fn new(raw: ffi::LeptrisXsltFnCall) -> FnCall<'a> {
        FnCall {
            raw,
            _mark: PhantomData,
        }
    }

    /// Number of arguments passed to the call.
    pub fn arg_count(&self) -> usize {
        unsafe { ffi::leptris_xslt_fn_arg_count(self.raw) }
    }

    /// The kind of argument `index` (`FnArgKind::Other` for an
    /// out-of-range index).
    pub fn arg_kind(&self, index: usize) -> FnArgKind {
        match unsafe { ffi::leptris_xslt_fn_arg_kind(self.raw, index) } {
            ffi::LEPTRIS_XSLT_FN_ARG_STRING => FnArgKind::String,
            ffi::LEPTRIS_XSLT_FN_ARG_NUMBER => FnArgKind::Number,
            ffi::LEPTRIS_XSLT_FN_ARG_BOOLEAN => FnArgKind::Boolean,
            ffi::LEPTRIS_XSLT_FN_ARG_NODESET => FnArgKind::NodeSet,
            ffi::LEPTRIS_XSLT_FN_ARG_SEQUENCE => FnArgKind::Sequence,
            _ => FnArgKind::Other,
        }
    }

    /// XPath string value of argument `index`: strings are returned
    /// directly; numbers, booleans and node-sets convert per XPath
    /// rules. `None` for an out-of-range index or non-UTF-8 content.
    pub fn arg_string(&self, index: usize) -> Option<&str> {
        unsafe { cstr_str(ffi::leptris_xslt_fn_arg_string(self.raw, index)) }
    }

    /// XPath number value of argument `index`. `None` for an
    /// out-of-range index.
    pub fn arg_number(&self, index: usize) -> Option<f64> {
        let mut v: f64 = 0.0;
        let ok = unsafe { ffi::leptris_xslt_fn_arg_number(self.raw, index, &mut v) };
        if ok != 0 {
            Some(v)
        } else {
            None
        }
    }

    /// XPath boolean value of argument `index`. `None` for an
    /// out-of-range index.
    pub fn arg_boolean(&self, index: usize) -> Option<bool> {
        let mut v: c_int = 0;
        let ok = unsafe { ffi::leptris_xslt_fn_arg_boolean(self.raw, index, &mut v) };
        if ok != 0 {
            Some(v != 0)
        } else {
            None
        }
    }

    /// Atomic type name of argument `index` (e.g.
    /// `"xs:untypedAtomic"`, `"xs:date"`), or `None` when untyped / not
    /// applicable.
    pub fn arg_type_name(&self, index: usize) -> Option<&str> {
        unsafe { cstr_str(ffi::leptris_xslt_fn_arg_type_name(self.raw, index)) }
    }

    /// Node count of a node-set argument (0 for any other kind).
    pub fn arg_node_count(&self, index: usize) -> usize {
        unsafe { ffi::leptris_xslt_fn_arg_node_count(self.raw, index) }
    }

    /// Node `node_index` of a node-set argument.
    pub fn arg_node(&self, index: usize, node_index: usize) -> Option<NodeHandle> {
        NodeHandle::wrap(unsafe { ffi::leptris_xslt_fn_arg_node(self.raw, index, node_index) })
    }

    /// Every node of a node-set argument (empty for other kinds).
    pub fn arg_nodes(&self, index: usize) -> Vec<NodeHandle> {
        let n = self.arg_node_count(index);
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            if let Some(h) = self.arg_node(index, i) {
                out.push(h);
            }
        }
        out
    }

    /// Item count of argument `index`: 1 for an atomic scalar, the
    /// node count for a node-set, the member count for a sequence, 0
    /// for an empty value.
    pub fn arg_item_count(&self, index: usize) -> usize {
        unsafe { ffi::leptris_xslt_fn_arg_item_count(self.raw, index) }
    }

    /// String value of item `item_index` of argument `index`.
    pub fn arg_item_string(&self, index: usize, item_index: usize) -> Option<&str> {
        unsafe {
            cstr_str(ffi::leptris_xslt_fn_arg_item_string(
                self.raw, index, item_index,
            ))
        }
    }

    /// The XPath focus's context item (a source/result node handle);
    /// `None` when the focus item is not a node or when there is no
    /// context.
    pub fn context_node(&self) -> Option<NodeHandle> {
        NodeHandle::wrap(unsafe { ffi::leptris_xslt_fn_context_node(self.raw) })
    }

    /// The XSLT `current()` node of the template / `xsl:for-each` in
    /// flight (`None` outside one).
    pub fn current_node(&self) -> Option<NodeHandle> {
        NodeHandle::wrap(unsafe { ffi::leptris_xslt_fn_current_node(self.raw) })
    }

    /// XPath focus position (1-based) of the call site.
    pub fn context_position(&self) -> f64 {
        unsafe { ffi::leptris_xslt_fn_context_position(self.raw) }
    }

    /// XPath focus size of the call site.
    pub fn context_size(&self) -> f64 {
        unsafe { ffi::leptris_xslt_fn_context_size(self.raw) }
    }

    /// Resolve a namespace prefix in the calling instruction's
    /// in-scope stylesheet bindings (then the pre-bound `fn`/`xs`/
    /// `math`/`map`/`array`/`err` prefixes, then the context node's
    /// in-scope declarations). An empty prefix resolves the default
    /// namespace. `None` when unbound.
    pub fn namespace_uri(&self, prefix: &str) -> Option<&str> {
        let c_prefix = CString::new(prefix).ok()?;
        unsafe { cstr_str(ffi::leptris_xslt_fn_namespace_uri(self.raw, c_prefix.as_ptr())) }
    }

    /* ---- Imperative result setters (equivalent to returning the
     * corresponding FnReturn; return Ok(FnReturn::Empty) from the
     * callback so the returned value does not overwrite them) ---- */

    /// Set the call's result to a string (copied; truncated at an
    /// interior NUL as a C string would be).
    pub fn return_string(&self, value: &str) {
        let c = cstring_trunc(value);
        unsafe { ffi::leptris_xslt_fn_return_string(self.raw, c.as_ptr()) }
    }

    /// Set the call's result to a number.
    pub fn return_number(&self, value: f64) {
        unsafe { ffi::leptris_xslt_fn_return_number(self.raw, value) }
    }

    /// Set the call's result to a boolean.
    pub fn return_boolean(&self, value: bool) {
        unsafe {
            ffi::leptris_xslt_fn_return_boolean(self.raw, if value { 1 } else { 0 })
        }
    }

    /// Set the call's result to a node-set of borrowed node handles
    /// (the pointer array is copied).
    pub fn return_nodes(&self, nodes: &[NodeHandle]) {
        let ptrs: Vec<ffi::LeptrisNodeRef> = nodes.iter().map(|n| n.raw).collect();
        let (ptr, count) = if ptrs.is_empty() {
            (std::ptr::null(), 0)
        } else {
            (ptrs.as_ptr(), ptrs.len())
        };
        unsafe { ffi::leptris_xslt_fn_return_nodes(self.raw, ptr, count) }
    }

    /// Set the call's result to the empty string (the engine's
    /// default when nothing is returned).
    pub fn return_empty(&self) {
        unsafe { ffi::leptris_xslt_fn_return_string(self.raw, b"\0".as_ptr() as *const c_char) }
    }

    /// Fail the call: records `code` (e.g. `"FOER0000"`; empty =
    /// none) and `message` on the XPath error channel and aborts the
    /// transform. The callback may return `Ok(FnReturn::Empty)` (or
    /// anything) afterwards — the recorded failure wins.
    pub fn fail(&self, code: &str, message: &str) {
        let c_code = cstring_trunc(code);
        let c_message = cstring_trunc(message);
        unsafe { ffi::leptris_xslt_fn_fail(self.raw, c_code.as_ptr(), c_message.as_ptr()) }
    }
}

struct StateEntry<S, I, F> {
    init: I,
    callback: F,
    _state: PhantomData<fn() -> S>,
}

unsafe extern "C" fn stateless_trampoline<F>(
    call: ffi::LeptrisXsltFnCall,
    user_data: *mut c_void,
) -> c_int
where
    F: Fn(&FnCall<'_>) -> FnResult + Send + Sync + 'static,
{
    if user_data.is_null() {
        return 1;
    }
    let f = &*(user_data as *const F);
    let view = FnCall::new(call);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&view)))
        .unwrap_or_else(|_| Err(FnError::new("FOER0000", "extension function panicked")));
    apply_result(&view, result)
}

unsafe extern "C" fn stateless_free<F>(user_data: *mut c_void) {
    if !user_data.is_null() {
        drop(Box::from_raw(user_data as *mut F));
    }
}

unsafe extern "C" fn state_trampoline<S, I, F>(
    call: ffi::LeptrisXsltFnCall,
    user_data: *mut c_void,
) -> c_int
where
    S: 'static,
    I: Fn() -> S + Send + Sync + 'static,
    F: Fn(&FnCall<'_>, &mut S) -> FnResult + Send + Sync + 'static,
{
    if user_data.is_null() {
        return 1;
    }
    let entry = &*(user_data as *const StateEntry<S, I, F>);
    let view = FnCall::new(call);
    let state_ptr = ffi::leptris_xslt_fn_state(call) as *mut S;
    let result = if state_ptr.is_null() {
        Err(FnError::new(
            "FOER0000",
            "extension function state unavailable",
        ))
    } else {
        let state: &mut S = &mut *state_ptr;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            (entry.callback)(&view, state)
        }))
        .unwrap_or_else(|_| Err(FnError::new("FOER0000", "extension function panicked")))
    };
    apply_result(&view, result)
}

unsafe extern "C" fn state_init<S, I, F>(user_data: *mut c_void) -> *mut c_void
where
    S: 'static,
    I: Fn() -> S + Send + Sync + 'static,
    F: Fn(&FnCall<'_>, &mut S) -> FnResult + Send + Sync + 'static,
{
    if user_data.is_null() {
        return std::ptr::null_mut();
    }
    let entry = &*(user_data as *const StateEntry<S, I, F>);
    let state = (entry.init)();
    Box::into_raw(Box::new(state)) as *mut c_void
}

unsafe extern "C" fn state_free<S, I, F>(state: *mut c_void, _user_data: *mut c_void)
where
    S: 'static,
    I: Fn() -> S + Send + Sync + 'static,
    F: Fn(&FnCall<'_>, &mut S) -> FnResult + Send + Sync + 'static,
{
    if !state.is_null() {
        drop(Box::from_raw(state as *mut S));
    }
}

unsafe extern "C" fn state_user_free<S, I, F>(user_data: *mut c_void)
where
    S: 'static,
    I: Fn() -> S + Send + Sync + 'static,
    F: Fn(&FnCall<'_>, &mut S) -> FnResult + Send + Sync + 'static,
{
    if !user_data.is_null() {
        drop(Box::from_raw(user_data as *mut StateEntry<S, I, F>));
    }
}

fn apply_result(call: &FnCall<'_>, result: FnResult) -> c_int {
    match result {
        Ok(FnReturn::Empty) => 0,
        Ok(FnReturn::String(s)) => {
            call.return_string(&s);
            0
        }
        Ok(FnReturn::Number(v)) => {
            call.return_number(v);
            0
        }
        Ok(FnReturn::Boolean(b)) => {
            call.return_boolean(b);
            0
        }
        Ok(FnReturn::Nodes(nodes)) => {
            call.return_nodes(&nodes);
            0
        }
        Err(e) => {
            call.fail(&e.code, &e.message);
            1
        }
    }
}

/// `ns_uri` as the C API wants it: NULL means the empty namespace.
fn ns_ptr(ns: &CString) -> *const c_char {
    if ns.as_bytes().is_empty() {
        std::ptr::null()
    } else {
        ns.as_ptr()
    }
}

fn cstring_trunc(s: &str) -> CString {
    let bytes = match s.as_bytes().iter().position(|&b| b == 0) {
        Some(i) => &s.as_bytes()[..i],
        None => s.as_bytes(),
    };
    CString::new(bytes).unwrap_or_default()
}

unsafe fn cstr_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        None
    } else {
        CStr::from_ptr(p).to_str().ok()
    }
}

/// Bind the engine's EXSLT extension functions (`exsl:node-set`,
/// `exsl:...` date/string helpers) on `doc` before a transform —
/// the ruby/py bindings enable this by default.
pub fn exslt_enable(doc: &Document) -> Result<()> {
    let st = unsafe { ffi::leptris_exslt_enable(doc.raw) };
    if st == ffi::LEPTRIS_OK {
        Ok(())
    } else {
        Err(Error::from_status(st))
    }
}

/// The engine takes a FLAT name/value array and a PAIR count:
/// `[name0, value0, name1, value1, ...]` with `count = pairs`. The
/// anchored strings ride the call — the pointers borrow them.
struct Params {
    /// Only kept alive: every pointer in `ptrs` borrows these.
    _anchored: Vec<CString>,
    ptrs: Vec<*const c_char>,
}

impl Params {
    fn new(params: &[(&str, &str)]) -> Result<Params> {
        let mut anchored: Vec<CString> = Vec::with_capacity(params.len() * 2);
        for (name, value) in params {
            anchored.push(CString::new(*name).map_err(|_| Error::InvalidArg)?);
            anchored.push(CString::new(*value).map_err(|_| Error::InvalidArg)?);
        }
        let ptrs = anchored.iter().map(|s| s.as_ptr()).collect();
        Ok(Params {
            _anchored: anchored,
            ptrs,
        })
    }

    fn as_ptr(&self) -> *const *const c_char {
        self.ptrs.as_ptr()
    }
}

fn take_string(raw: *mut c_char) -> Result<String> {
    if raw.is_null() {
        return Err(Error::Xpath);
    }
    unsafe {
        let s = CStr::from_ptr(raw).to_string_lossy().into_owned();
        ffi::leptris_free_string(raw);
        Ok(s)
    }
}

impl Drop for Stylesheet {
    fn drop(&mut self) {
        unsafe { ffi::leptris_xslt_free(self.raw) };
    }
}
