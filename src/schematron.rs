//! ISO Schematron validation — the engine's `leptris_schematron_*`
//! face (the third validation pillar).
//!
//! A schema parses once — optionally selecting a PHASE, which
//! activates only its patterns — then validates any number of
//! documents. Validity is zero failed asserts (`successful-report`
//! entries never invalidate). [`Schema::validate`] returns the SVRL
//! report as a queryable [`Document`], mirroring the ruby
//! `Leptris::XML::Schematron::Schema#validate` shape:
//!
//! ```no_run
//! use leptris::schematron::Schema;
//! use leptris::Document;
//!
//! let sch = Schema::compile(br#"<schema xmlns="http://purl.oclc.org/dsdl/schematron">
//!   <pattern><rule context="r"><assert test="count(e) = 1">one e only</assert></rule></pattern>
//! </schema>"#, None).unwrap();
//!
//! let doc = Document::parse(b"<r><e/><e/></r>").unwrap();
//! assert!(!sch.is_valid(&doc));
//!
//! let svrl = sch.validate(&doc).unwrap();
//! assert_eq!(svrl.xpath("count(//svrl:failed-assert)").unwrap().len(), 1);
//! ```

use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use crate::{ffi, Document, Error, Result};

/// A compiled Schematron schema (ISO/2025 vocabulary: `schema` /
/// `pattern` / `rule` / `assert` / `report` with `@context` /
/// `@test`; `queryBinding xslt`). Owns the engine handle; freed on
/// drop.
pub struct Schema {
    raw: *mut ffi::LeptrisSchematron,
}

impl Schema {
    /// Parse a schema from XML text (UTF-8).
    ///
    /// `phase` selects a phase by id — only the patterns that phase
    /// activates are evaluated; `None` (or `Some("")`) keeps every
    /// pattern.
    pub fn compile(sch: &[u8], phase: Option<&str>) -> Result<Schema> {
        let c_phase = match phase {
            Some(p) if !p.is_empty() => Some(CString::new(p).map_err(|_| Error::InvalidArg)?),
            _ => None,
        };
        let mut status: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
        let raw = unsafe {
            match c_phase.as_ref() {
                Some(phase) => ffi::leptris_schematron_parse_phase(
                    sch.as_ptr() as *const c_char,
                    sch.len(),
                    phase.as_ptr(),
                    &mut status,
                ),
                None => ffi::leptris_schematron_parse(
                    sch.as_ptr() as *const c_char,
                    sch.len(),
                    &mut status,
                ),
            }
        };
        finish(raw, status)
    }

    /// Parse a schema from a file path. `phase` as on [`Schema::compile`].
    pub fn compile_file(path: &str, phase: Option<&str>) -> Result<Schema> {
        let c_path = CString::new(path).map_err(|_| Error::InvalidArg)?;
        match phase {
            Some(p) if !p.is_empty() => {
                // The engine's file entry takes no phase; read the
                // bytes here and ride the phase entry.
                let bytes = std::fs::read(path).map_err(|_| Error::Io)?;
                let text = String::from_utf8(bytes).map_err(|_| Error::Parse)?;
                Schema::compile(text.as_bytes(), Some(p))
            }
            _ => {
                let mut status: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
                let raw =
                    unsafe { ffi::leptris_schematron_parse_file(c_path.as_ptr(), &mut status) };
                finish(raw, status)
            }
        }
    }

    /// Validate `doc`: `true` when it has zero failed asserts.
    pub fn is_valid(&self, doc: &Document) -> bool {
        unsafe { ffi::leptris_schematron_valid(self.raw, doc.raw) != 0 }
    }

    /// Validate `doc` and return the SVRL report as an owning
    /// [`Document`] — `svrl:schematron-output` with `failed-assert` /
    /// `successful-report` entries carrying `@test`, `@location` and
    /// `svrl:text`. Query it with [`Document::xpath`] like any other
    /// tree.
    pub fn validate(&self, doc: &Document) -> Result<Document> {
        let raw = unsafe { ffi::leptris_schematron_validate(self.raw, doc.raw) };
        if raw.is_null() {
            return Err(Error::Parse);
        }
        Ok(Document { raw })
    }

    /// The last schema-level error message, or `None`.
    /// Schema-owned; lives until drop.
    pub fn error(&self) -> Option<&str> {
        unsafe {
            let p = ffi::leptris_schematron_error(self.raw);
            if p.is_null() {
                None
            } else {
                let s = CStr::from_ptr(p).to_str().unwrap_or("");
                (!s.is_empty()).then_some(s)
            }
        }
    }
}

fn finish(raw: *mut ffi::LeptrisSchematron, status: ffi::LeptrisStatus) -> Result<Schema> {
    if raw.is_null() {
        return Err(Error::from_status(status));
    }
    Ok(Schema { raw })
}

impl Drop for Schema {
    fn drop(&mut self) {
        unsafe { ffi::leptris_schematron_free(self.raw) };
    }
}
