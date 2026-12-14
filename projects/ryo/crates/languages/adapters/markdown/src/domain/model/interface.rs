//! Scope resolution for a settled document.

use super::types::{Scoped, Sections};
use ryo_language::Position;

/// Resolve document and heading scopes in the order selected by the syntax reader.
pub(crate) trait ModelServicePort: Clone + Send + Sync + 'static {
    /// Report each root, then resolve each heading against the settled section index.
    fn visit_scopes<Output>(
        &self,
        sections: &Sections,
        roots: &[Position],
        headings: &[Position],
        output: &mut Output,
        visit: impl FnMut(&mut Output, Position, Scoped),
    );
}
