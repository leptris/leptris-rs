//! W3C XML Schema (XSD) validation — the engine's `leptris_xsd_*`
//! face.
//!
//! A schema compiles ONCE into an owned handle (freed on drop), then
//! validates any number of documents. Validation reports the
//! enumerated findings of the run — an empty list means the instance
//! is valid — mirroring the ruby `Leptris::XML::XSD::Schema` and the
//! python `leptris.XSD` shapes:
//!
//! ```no_run
//! use leptris::xsd::Schema;
//! use leptris::Document;
//!
//! let schema = Schema::compile(br#"<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema">
//!   <xs:element name="r"><xs:complexType><xs:sequence>
//!     <xs:element name="e" type="xs:string"/>
//!   </xs:sequence></xs:complexType></xs:element>
//! </xs:schema>"#).unwrap();
//!
//! let good = Document::parse(b"<r><e>x</e></r>").unwrap();
//! assert!(schema.validate(&good).unwrap().is_empty());
//!
//! let bad = Document::parse(b"<r><e>x</e><e>y</e></r>").unwrap();
//! assert!(!schema.validate(&bad).unwrap().is_empty());
//! ```

use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use crate::{ffi, Document, Error, Result};

/// One XSD validation finding — the engine's structured report record
/// (`LeptrisXsdErrorRecord`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// Failure class, one of the engine's stable names:
    /// `element-decl`, `attribute-use`, `content-model`,
    /// `simpleType-facet`, `type-resolution`, `assertion`,
    /// `identity-constraint`.
    pub kind: String,
    /// The declaring schema component's name (qualified where
    /// namespaced); `None` when the finding names no component.
    pub component: Option<String>,
    /// Instance source line (0 when unknown).
    pub line: u32,
    /// Instance source column (0 when unknown).
    pub column: u32,
    /// The failure message.
    pub message: String,
}

/// A compiled XSD schema. Owns the engine handle; freed on drop.
pub struct Schema {
    raw: *mut ffi::LeptrisXsdSchema,
}

impl Schema {
    /// Compile a schema from XML text (UTF-8).
    ///
    /// The engine answers a schema-level error (not well-formed, not
    /// an `xs:schema` document, an unresolvable component) with a
    /// non-`OK` status, surfaced here as `Err(Error::Parse)` — the
    /// handle and its parked message are released on the way out.
    pub fn compile(xsd: &[u8]) -> Result<Schema> {
        let mut status: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
        let raw = unsafe {
            ffi::leptris_xsd_compile(xsd.as_ptr() as *const c_char, xsd.len(), &mut status)
        };
        finish(raw, status)
    }

    /// Compile a schema from a file path: relative `xs:include` /
    /// `xs:import` / `xs:redefine` schemaLocations resolve against
    /// the schema's own directory.
    pub fn compile_file(path: &str) -> Result<Schema> {
        let c_path = CString::new(path).map_err(|_| Error::InvalidArg)?;
        let mut status: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
        let raw = unsafe { ffi::leptris_xsd_compile_file(c_path.as_ptr(), &mut status) };
        finish(raw, status)
    }

    /// Compile a SET of schema documents (paths) into one schema:
    /// every listed document's declarations merge, so imports resolve
    /// across the whole set (substitution-group members and derived
    /// types declared in importing documents are visible to the head).
    pub fn compile_set(paths: &[&str]) -> Result<Schema> {
        if paths.is_empty() {
            return Err(Error::InvalidArg);
        }
        let anchored: Vec<CString> = paths
            .iter()
            .map(|p| CString::new(*p))
            .collect::<std::result::Result<_, _>>()
            .map_err(|_| Error::InvalidArg)?;
        let ptrs: Vec<*const c_char> = anchored.iter().map(|p| p.as_ptr()).collect();
        let mut status: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
        let raw =
            unsafe { ffi::leptris_xsd_compile_set(ptrs.as_ptr(), ptrs.len(), &mut status) };
        finish(raw, status)
    }

    /// Number of top-level schema declarations the compiler
    /// recognized (0 is valid).
    pub fn declaration_count(&self) -> usize {
        unsafe { ffi::leptris_xsd_declaration_count(self.raw) }
    }

    /// The schema's effective XSD version: `"1.1"` when the root
    /// carries `@version="1.1"` (the engine then applies 1.1
    /// semantics — `xs:alternative` CTA, `xs:assert`), else `"1.0"`.
    pub fn version(&self) -> &'static str {
        unsafe {
            let p = ffi::leptris_xsd_version(self.raw);
            if p.is_null() {
                "1.0"
            } else {
                CStr::from_ptr(p).to_str().unwrap_or("1.0")
            }
        }
    }

    /// The engine's schema-level error message, or `None` when the
    /// schema compiled cleanly. Schema-owned; lives until drop.
    pub fn error(&self) -> Option<&str> {
        unsafe {
            let p = ffi::leptris_xsd_error(self.raw);
            if p.is_null() {
                None
            } else {
                let s = CStr::from_ptr(p).to_str().unwrap_or("");
                (!s.is_empty()).then_some(s)
            }
        }
    }

    /// Validate `doc` and return the findings of the run in report
    /// order: an empty `Vec` means the instance is valid. The next
    /// `validate` call replaces the engine's list.
    pub fn validate(&self, doc: &Document) -> Result<Vec<Violation>> {
        let rc = unsafe { ffi::leptris_xsd_validate(self.raw, doc.raw) };
        if rc < 0 {
            return Err(Error::InvalidArg);
        }
        let mut rows: *const ffi::LeptrisXsdErrorRecord = std::ptr::null();
        let n = unsafe { ffi::leptris_xsd_error_report(self.raw, &mut rows) };
        if n == 0 || rows.is_null() {
            return Ok(Vec::new());
        }
        let records = unsafe { std::slice::from_raw_parts(rows, n) };
        Ok(records
            .iter()
            .map(|r| Violation {
                kind: read_str(r.kind).unwrap_or_default(),
                component: read_str(r.component),
                line: r.line,
                column: r.column,
                message: read_str(r.message).unwrap_or_default(),
            })
            .collect())
    }

    /// Validate `doc`: `true` when the instance is valid.
    pub fn is_valid(&self, doc: &Document) -> Result<bool> {
        let rc = unsafe { ffi::leptris_xsd_validate(self.raw, doc.raw) };
        if rc < 0 {
            Err(Error::InvalidArg)
        } else {
            Ok(rc == 1)
        }
    }
}

/// The engine answers a schema-level error with an error-carrying
/// handle plus a non-`OK` status — the status is authoritative, so
/// the handle is released and the status surfaced.
fn finish(raw: *mut ffi::LeptrisXsdSchema, status: ffi::LeptrisStatus) -> Result<Schema> {
    if status != ffi::LEPTRIS_OK {
        if !raw.is_null() {
            unsafe { ffi::leptris_xsd_free(raw) };
        }
        return Err(Error::from_status(status));
    }
    if raw.is_null() {
        return Err(Error::from_status(status));
    }
    Ok(Schema { raw })
}

fn read_str(p: *const c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
    }
}

impl Drop for Schema {
    fn drop(&mut self) {
        unsafe { ffi::leptris_xsd_free(self.raw) };
    }
}
