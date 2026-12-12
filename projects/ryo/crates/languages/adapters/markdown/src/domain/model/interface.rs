//! Scope resolution for a settled document.

use super::types::{Scoped, Sections};
use ryo_language::Position;

/// Resolve document and heading scopes in the order selected by the syntax reader.
pub(crate) trait Model {
    /// Report each root, then resolve each heading against the settled section index.
    fn visit_scopes(
        &self,
        sections: &Sections,
        roots: &[Position],
        headings: &[Position],
        visit: impl FnMut(Position, Scoped),
    );
}
