//! Contract for settling sections and querying owners, scopes, and definitions over a walked file.

use crate::domain::file_view::types::{MarkdownFile, MarkdownSyntax, SectionedFile};
use crate::domain::labels::types::Defined;
use crate::domain::model::types::{Holding, Sections};
use ryo_language::{NodeId, Position};

/// Operations computing section nesting and semantic ownership over a walked Markdown file.
pub(crate) trait WalkedModel {
    /// Settles sections on first call and splits `file` into sections, syntax view, and row buffers.
    fn sectioned<'a, K>(&self, file: &'a mut MarkdownFile<'_, K>) -> SectionedFile<'a, K>
    where
        K: ryo_language::Instruments;

    /// Returns the innermost section holding `at`, or the document.
    fn holding(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        sections: &Sections,
        at: Position,
    ) -> Holding;

    /// Returns the owning node id of `at` (holding section heading or document root).
    fn owner(
        &self,
        syntax: &MarkdownSyntax<'_, impl ryo_language::Instruments>,
        sections: &Sections,
        at: Position,
    ) -> NodeId;

    /// Returns what the construct at `at` defines (section, label, or nothing).
    fn defined<'a>(
        &self,
        syntax: &MarkdownSyntax<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> Defined<'a>;
}
