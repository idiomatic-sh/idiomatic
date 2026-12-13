//! Contract for classifying HTML DOM nodes into sections, anchors, references, and prose runs.

use crate::domain::file_view::types::{HtmlFile, TextBuffer};
use crate::domain::syntax::types::{Defined, Reference, Rootness, Section, Wording};
use ryo_language::{FileTree, Position};

/// Operations over a finished HTML `FileTree` used by relation fills.
pub(crate) trait WalkedValues {
    /// Write defines rows from the completed HTML tree.
    fn defines_rows(
        &self,
        file: &mut HtmlFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::DefinesRow>,
    );
    /// Write prose rows from the completed HTML tree.
    fn prose_rows(
        &self,
        file: &mut HtmlFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ProseRow>,
    );
    /// Write scope rows from the completed HTML tree.
    fn scope_rows(
        &self,
        file: &HtmlFile<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ScopeRow>,
    );
    /// Write reference rows from the completed HTML tree.
    fn reference_rows(
        &self,
        file: &HtmlFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ReferenceRow>,
    );
    /// Whether `at` is the root of the tree.
    fn is_root(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Rootness;

    /// Whether an element starts a document section.
    fn section(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Section;

    /// The closest section containing a node, or the document root.
    fn owner(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Position;

    /// What the element or attribute at `at` defines.
    fn defined(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Defined;

    /// Writes the title of a section heading into `out` (cleared first), words one space apart.
    fn section_name_into(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        heading: Position,
        out: &mut TextBuffer,
    );

    /// Whether the attribute at `at` holds a URL reference.
    fn reference(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position)
    -> Reference;

    /// The section that holds the run of the element at `at`: the element itself when it is one.
    fn run_owner(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Position;

    /// Whether the element at `at` holds a run of its own with at least one readable word.
    fn run_words(&self, tree: &FileTree<impl ryo_language::Instruments>, at: Position) -> Wording;

    /// Writes the joined prose run of the element at `at` into `out` (cleared first).
    fn run_name_into(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        at: Position,
        out: &mut TextBuffer,
    );
}
