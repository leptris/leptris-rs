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

use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use crate::{ffi, Document, Error, Result};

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
        let raw =
            unsafe { ffi::leptris_xslt_parse(xsl.as_ptr() as *const c_char, xsl.len()) };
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
    pub fn apply_with_params(
        &self,
        doc: &Document,
        params: &[(&str, &str)],
    ) -> Result<Document> {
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
