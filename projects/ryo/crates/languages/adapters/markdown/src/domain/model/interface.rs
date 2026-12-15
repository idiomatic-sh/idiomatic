//! Scope resolution for a settled document.

use super::types::{HeadingScope, Sections};
use ryo_language::Position;

/// Resolve document and heading scopes in the order selected by the syntax reader.
pub(crate) trait ModelServicePort: Clone + Send + Sync + 'static {
    /// Report each root, then resolve each heading against the settled section index.
    fn visit_scopes<'a>(
        &'a self,
        sections: &'a Sections,
        roots: &'a [Position],
        headings: &'a [Position],
    ) -> impl Iterator<Item = HeadingScope> + 'a;
}
