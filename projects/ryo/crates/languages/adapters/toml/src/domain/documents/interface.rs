//! Contract for classifying TOML document key elements.
use super::types::{DocumentStep, Keyness};
use crate::domain::file_view::types::TomlSyntax;
use crate::domain::syntax::types::Kind;
use ryo_language::Instruments;
use ryo_language::Position;

/// Operations classifying document key parts.
pub(crate) trait DocumentsServicePort<I: Instruments>:
    Clone + Send + Sync + 'static
{
    /// Whether an element of `kind` can be a part of a key.
    fn keyness(&self, kind: Kind) -> Keyness;

    /// Walk headers and their key-values in source order.
    fn visit_document<'a>(
        &'a self,
        tree: &'a TomlSyntax<'_>,
        root: Position,
    ) -> impl Iterator<Item = DocumentStep> + 'a;
}
