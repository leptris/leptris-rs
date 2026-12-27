//! XQuery 1.0 — the engine's `leptris_xquery_*` face.
//!
//! A query compiles once (prolog + body: `declare variable` /
//! `declare namespace` / `declare function local:*`, FLWOR or a plain
//! XPath body) and then evaluates against any document. Results reuse
//! the XPath result handle, so they read through [`XPathResult`] —
//! FLWOR results arrive on the sequence channel, plain expressions
//! keep their XPath result type:
//!
//! ```no_run
//! use leptris::{xquery, Document};
//!
//! let doc = Document::parse(b"<r><item qty='4'><name>a</name></item>\
//!   <item qty='1'><name>b</name></item></r>").unwrap();
//! let big = xquery::eval(&doc, "for $i in //item where $i/@qty > 3
//!   return <big>{$i/name/text()}</big>").unwrap();
//! assert_eq!(big.to_string(), "<big>a</big>");
//!
//! // compile once, evaluate many
//! let query = xquery::Query::compile("count(//item)").unwrap();
//! assert_eq!(query.eval(&doc).unwrap().number(), 2.0);
//! ```

use std::ffi::CString;
use std::os::raw::c_char;

use crate::{ffi, Document, Error, Result, XPathResult};

/// A compiled XQuery query. Owns the engine handle; freed on drop.
pub struct Query {
    raw: *mut ffi::LeptrisXQuery,
}

impl Query {
    /// Compile a query (prolog + body). A syntax error is
    /// `Err(Error::Xpath)` — the class the ruby binding raises for a
    /// query that will not compile.
    pub fn compile(expr: &str) -> Result<Query> {
        let c_expr = CString::new(expr).map_err(|_| Error::InvalidArg)?;
        let raw = unsafe { ffi::leptris_xquery_parse(c_expr.as_ptr(), c_expr.as_bytes().len()) };
        if raw.is_null() {
            return Err(Error::Xpath);
        }
        Ok(Query { raw })
    }

    /// Evaluate the query against the whole document (the context
    /// node is the document root).
    pub fn eval<'doc>(&self, doc: &'doc Document) -> Result<XPathResult<'doc>> {
        let raw = unsafe {
            ffi::leptris_xquery_eval(self.raw, doc.raw, std::ptr::null_mut())
        };
        wrap(raw)
    }

    /// [`Query::eval`] with external-variable bindings: each entry
    /// binds a `declare variable $name external` declaration. Values
    /// are XPath EXPRESSIONS evaluated in an empty context (QT3
    /// `<param select>` semantics) — `"21 * 2"` binds 42, `"'text'"`
    /// binds the string. A binding overrides the declaration's
    /// default initializer.
    pub fn eval_with_params<'doc>(
        &self,
        doc: &'doc Document,
        params: &[(&str, &str)],
    ) -> Result<XPathResult<'doc>> {
        let flat = Params::new(params)?;
        let raw = unsafe {
            ffi::leptris_xquery_eval_params(
                self.raw,
                doc.raw,
                std::ptr::null_mut(),
                flat.names().as_ptr(),
                flat.selects().as_ptr(),
                params.len(),
            )
        };
        wrap(raw)
    }
}

/// Compile and evaluate `expr` against `doc` in one step — the
/// one-shot form of [`Query::compile`] + [`Query::eval`]. A query that
/// runs more than once should be compiled once instead.
pub fn eval<'doc>(doc: &'doc Document, expr: &str) -> Result<XPathResult<'doc>> {
    Query::compile(expr)?.eval(doc)
}

/// The engine takes parallel name/select arrays; the anchored
/// strings ride the call.
struct Params {
    _anchored: Vec<CString>,
    names: Vec<*const c_char>,
    selects: Vec<*const c_char>,
}

impl Params {
    fn new(params: &[(&str, &str)]) -> Result<Params> {
        let mut anchored: Vec<CString> = Vec::with_capacity(params.len() * 2);
        let mut names = Vec::with_capacity(params.len());
        let mut selects = Vec::with_capacity(params.len());
        for (name, select) in params {
            anchored.push(CString::new(*name).map_err(|_| Error::InvalidArg)?);
            names.push(anchored.last().unwrap().as_ptr());
            anchored.push(CString::new(*select).map_err(|_| Error::InvalidArg)?);
            selects.push(anchored.last().unwrap().as_ptr());
        }
        Ok(Params {
            _anchored: anchored,
            names,
            selects,
        })
    }

    fn names(&self) -> &[*const c_char] {
        &self.names
    }

    fn selects(&self) -> &[*const c_char] {
        &self.selects
    }
}

fn wrap<'doc>(raw: *mut ffi::LeptrisXPathResult) -> Result<XPathResult<'doc>> {
    if raw.is_null() {
        return Err(Error::Xpath);
    }
    Ok(XPathResult {
        raw,
        doc: std::marker::PhantomData,
    })
}

impl Drop for Query {
    fn drop(&mut self) {
        unsafe { ffi::leptris_xquery_free(self.raw) };
    }
}
