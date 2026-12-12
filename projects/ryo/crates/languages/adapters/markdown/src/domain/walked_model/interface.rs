//! Contract for settling sections and querying owners, scopes, and definitions over a walked file.

use crate::domain::file_view::types::{MarkdownFile, MarkdownSyntax, SectionedFile};
use crate::domain::labels::types::Defined;
use crate::domain::model::types::{Holding, Scoped, Section, Sections};
use ryo_language::{NodeId, Position};

/// Operations computing section nesting and semantic ownership over a walked Markdown file.
pub(crate) trait WalkedModel {
    /// Settles sections on first call and splits `file` into sections, syntax view, and row buffers.
    fn sectioned<'a, V>(&self, file: &'a mut MarkdownFile<'_, V>) -> SectionedFile<'a>
    where
        V: SettleSections;

    /// Returns the innermost section holding `at`, or the document.
    fn holding(&self, syntax: &MarkdownSyntax<'_>, sections: &Sections, at: Position) -> Holding;

    /// Returns the owning node id of `at` (holding section heading or document root).
    fn owner(&self, syntax: &MarkdownSyntax<'_>, sections: &Sections, at: Position) -> NodeId;

    /// Returns the section opened by `heading`, if any.
    fn opened_by(&self, sections: &Sections, heading: Position) -> Option<Section>;

    /// Returns the scope opened at `at` (document, section, or nothing).
    fn scoped(&self, syntax: &MarkdownSyntax<'_>, sections: &Sections, at: Position) -> Scoped;

    /// Returns what the construct at `at` defines (section, label, HTML anchors, or nothing).
    fn defined<'a>(&self, syntax: &MarkdownSyntax<'a>, at: Position) -> Defined<'a>;
}

/// Resolve the file model once when the first dependent relation requests it.
pub(crate) trait SettleSections {
    /// Populates `sections` with every heading-opened section of `syntax`.
    fn settle(&self, syntax: &MarkdownSyntax<'_>, sections: &mut Sections);
}
