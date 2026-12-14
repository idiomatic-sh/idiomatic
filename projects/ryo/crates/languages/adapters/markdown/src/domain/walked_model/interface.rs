//! Contract for settling sections and querying owners, scopes, and definitions over a walked file.

use crate::domain::file_view::types::{MarkdownFile, MarkdownSyntax, SectionedFile};
use crate::domain::labels::types::Defined;
use crate::domain::model::types::{Holding, Sections};
use ryo_language::Position;

/// Operations computing section nesting and semantic ownership over a walked Markdown file.
pub(crate) trait WalkedModelServicePort<I: ryo_language::Instruments>:
    Clone + Send + Sync + 'static
{
    /// Settles sections on first call and splits `file` into sections, syntax view, and row buffers.
    fn sectioned<'a>(&self, file: &'a mut MarkdownFile<'_, I>) -> SectionedFile<'a, I>;

    /// Returns the innermost section holding `at`, or the document.
    fn holding(&self, syntax: &MarkdownSyntax<'_, I>, sections: &Sections, at: Position)
    -> Holding;

    /// Return the owning heading or root position. The writer encodes both row IDs with one codec.
    fn owner(&self, syntax: &MarkdownSyntax<'_, I>, sections: &Sections, at: Position) -> Position;

    /// Returns what the construct at `at` defines (section, label, or nothing).
    fn defined<'a>(&self, syntax: &MarkdownSyntax<'a, I>, at: Position) -> Defined<'a>;
}
