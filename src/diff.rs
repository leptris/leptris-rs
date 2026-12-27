//! Tree diff between two documents — the engine's `leptris_diff_*`
//! face.
//!
//! Equal subtrees prune in O(1) via the content-defined Merkle
//! digest; diverging regions align through an LCS on child digests,
//! then same-named elements recurse. Attribute add/remove are
//! `UpdateAttr` ops with an empty side.
//!
//! ```no_run
//! use leptris::diff::{self, DiffOpKind};
//! use leptris::Document;
//!
//! let a = Document::parse(b"<r><item><price>3</price></item></r>").unwrap();
//! let b = Document::parse(b"<r><item><price>4</price></item></r>").unwrap();
//!
//! let d = diff::open(&a, &b, diff::Options::default()).unwrap();
//! assert_eq!(d.ops()[0].kind, DiffOpKind::UpdateText);
//! assert_eq!(d.ops()[0].path, "/r/item/price");
//! assert_eq!(d.ops()[0].before, "3");
//! assert_eq!(d.ops()[0].after, "4");
//!
//! // the boolean fast path: zero ops means the trees are identical
//! assert!(diff::identical(&a, &a, diff::Options::default()).unwrap());
//! ```

use std::ffi::CStr;
use std::fmt;
use std::os::raw::c_char;

use crate::{ffi, Document, Error, Result};

/// The kind of an edit-script op (`LeptrisDiffOpType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffOpKind {
    /// A child element present only in the "after" document.
    Insert,
    /// A child element present only in the "before" document.
    Delete,
    /// A text content change.
    UpdateText,
    /// An attribute value change, addition or removal.
    UpdateAttr,
    /// A kind this binding does not name (the enum appends).
    Unknown(i32),
}

/// One op of the ordered edit script. Paths are root-relative
/// (`"/r/item[2]/price"`); `before` / `after` carry the op's payload
/// (attribute value or text) and are empty where the op has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Op {
    pub kind: DiffOpKind,
    /// The attribute name for `UpdateAttr`, the element name for
    /// `Insert`/`Delete`, empty for `UpdateText`.
    pub name: String,
    pub path: String,
    pub before: String,
    pub after: String,
}

/// Flags for the diff computation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    /// Treat whitespace-only text nodes as absent.
    pub ignore_ws_text: bool,
}

/// An edit script between two documents. Owns the engine handle
/// (every op string with it); freed on drop.
pub struct Diff {
    raw: *mut ffi::LeptrisDiff,
}

/// Compute the ordered edit script from `a` ("before") to `b`
/// ("after").
pub fn open(a: &Document, b: &Document, options: Options) -> Result<Diff> {
    let flags = if options.ignore_ws_text {
        ffi::LEPTRIS_DIFF_IGNORE_WS_TEXT
    } else {
        ffi::LEPTRIS_DIFF_DEFAULT
    };
    let mut status: ffi::LeptrisStatus = ffi::LEPTRIS_OK;
    let raw = unsafe { ffi::leptris_diff(a.raw, b.raw, flags, &mut status) };
    if raw.is_null() {
        return Err(Error::from_status(status));
    }
    Ok(Diff { raw })
}

/// The boolean fast path: are the two trees structurally identical?
/// Zero ops means identical — the digest pruning makes the common
/// equal case O(1) per subtree.
pub fn identical(a: &Document, b: &Document, options: Options) -> Result<bool> {
    Ok(open(a, b, options)?.is_empty())
}

impl Diff {
    /// The op list in document order.
    pub fn ops(&self) -> Vec<Op> {
        (0..self.len())
            .map(|i| self.op(i).expect("index is inside the op list"))
            .collect()
    }

    /// The op at `index` (`None` out of range).
    pub fn op(&self, index: usize) -> Option<Op> {
        if index >= self.len() {
            return None;
        }
        Some(Op {
            kind: match unsafe { ffi::leptris_diff_op_type(self.raw, index) } {
                ffi::LEPTRIS_DIFF_INSERT => DiffOpKind::Insert,
                ffi::LEPTRIS_DIFF_DELETE => DiffOpKind::Delete,
                ffi::LEPTRIS_DIFF_UPDATE_TEXT => DiffOpKind::UpdateText,
                ffi::LEPTRIS_DIFF_UPDATE_ATTR => DiffOpKind::UpdateAttr,
                other => DiffOpKind::Unknown(other),
            },
            name: read_str(unsafe { ffi::leptris_diff_op_name(self.raw, index) }),
            path: read_str(unsafe { ffi::leptris_diff_op_path(self.raw, index) }),
            before: read_str(unsafe { ffi::leptris_diff_op_before(self.raw, index) }),
            after: read_str(unsafe { ffi::leptris_diff_op_after(self.raw, index) }),
        })
    }

    /// Number of ops in the edit script (0 = identical trees).
    pub fn len(&self) -> usize {
        unsafe { ffi::leptris_diff_op_count(self.raw) }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The engine's own line-per-op text form:
    /// `'- <path> @<attr> "<before>" -> "<after>"'` for `UpdateAttr`,
    /// `'~ <path> ...'` for `UpdateText`, `'+ <path> <<name>>'` for
    /// `Insert`, `'x <path> <<name>>'` for `Delete`.
    pub fn serialize(&self) -> Result<String> {
        let raw = unsafe { ffi::leptris_diff_serialize(self.raw) };
        if raw.is_null() {
            return Err(Error::Memory);
        }
        unsafe {
            let s = CStr::from_ptr(raw).to_string_lossy().into_owned();
            ffi::leptris_free_string(raw);
            Ok(s)
        }
    }
}

fn read_str(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() }
    }
}

impl fmt::Display for Diff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.serialize().unwrap_or_default())
    }
}

impl Drop for Diff {
    fn drop(&mut self) {
        unsafe { ffi::leptris_diff_free(self.raw) };
    }
}
