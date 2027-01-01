//! XSLT 3.0 — the engine's 3.0 processor lane.
//!
//! libleptris serves XSLT 1.0 through 3.0 through ONE compiled-
//! stylesheet face: the processor reads the stylesheet root's
//! `version` attribute and applies that version's semantics (`if`
//! expressions, `xsl:iterate`, `xsl:try`/`xsl:catch`, `xsl:on-empty`,
//! `xsl:accumulator`, `xsl:merge`, `xsl:for-each-group`, `xsl:map`,
//! `xsl:evaluate`, ...). This module therefore re-exports
//! [`Stylesheet`] so a host can name the 3.0 lane explicitly — the
//! ruby and python bindings pin the same contract ("XSLT 1.0–3.0
//! through the generic parse/apply face").
//!
//! ```no_run
//! use leptris::xslt30::Stylesheet;
//! use leptris::Document;
//!
//! let style = Stylesheet::compile(br#"<xsl:stylesheet
//!   xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0">
//!   <xsl:template match="/"><o>
//!     <xsl:value-of select="if (count(//i) > 1) then 'many' else 'few'"/>
//!   </o></xsl:template>
//! </xsl:stylesheet>"#).unwrap();
//!
//! let doc = Document::parse(b"<r><i>a</i><i>b</i></r>").unwrap();
//! assert_eq!(style.apply(&doc).unwrap().root().unwrap().text(), Some("many"));
//! ```

pub use crate::xslt::Stylesheet;
pub use crate::xslt::{
    last_stream_error, CompileOptions, FnArgKind, FnCall, FnError, FnResult, FnReturn, NodeHandle,
    SchemaResolver, StreamOptions, ValidationMode,
};
