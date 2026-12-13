//! Contract for extracting module facts and import specifiers from a parsed Rust file.

use crate::domain::fact_notes::types::Note;
use crate::domain::fact_notes::types::{
    DeclaredNote, NoteFlag, NoteName, NotePath, StepNote, WrittenNote,
};
use crate::domain::syntax::types::LexemeText;
use ryo_language::{ByteSpan, Decoded, ElementReads};
use ryo_language::{Flag, Position, Tree};

/// Operations extracting module notes and `#[path = ...]` specifiers from a syntax tree.
pub(crate) trait FactExtraction {
    /// The extractor bound to the collaborators chosen for this provider.
    type Extractor<I: ryo_language::Instruments, E: ElementReads, D: Decoded>: ExtractNote;
    /// Reports whether the string literal at `at` is a `#[path = "..."]` module import specifier.
    fn specifier(&self, tree: &Tree<'_>, at: Position) -> Flag;
}

/// Extract a complete file note before passing it to the codec.
pub(crate) trait ExtractNote {
    /// Provider selection for elements.
    type Elements;
    /// Provider selection for decoded.
    type Decoded;
    /// Provider selection for instruments.
    type Instruments;
    /// Bind element navigation and decoding for all notes produced on this worker.
    fn new(
        elements: Self::Elements,
        decoded: Self::Decoded,
        instruments: Self::Instruments,
    ) -> Self;
    /// The name a `NAME` or `NAME_REF` at `at` holds, stripping raw identifier prefix `r#`.
    fn first_token<'a>(&self, tree: &Tree<'a>, at: Position) -> Option<LexemeText<'a>>;
    /// Every `mod` declaration among the children of `node`, in source order.
    fn declarations<'a>(
        &self,
        tree: &Tree<'a>,
        node: Position,
        around: &mut Vec<StepNote<'a>>,
        declared: &mut Vec<DeclaredNote<'a>>,
    );
    /// Whether `item` carries `#[cfg(test)]`, its whitespace left out.
    fn test_attribute(&self, tree: &Tree<'_>, item: Position) -> NoteFlag;
    /// The value of `item`'s `#[path = "..."]`, when it has one.
    fn path_attribute(&self, tree: &Tree<'_>, item: Position) -> Option<NotePath>;
    /// Every `use` target and every outermost path of two segments or more in the file.
    fn written_paths<'a>(&self, tree: &Tree<'a>, out: &mut Vec<WrittenNote<'a>>);
    /// The names of the inline `mod name { ... }` blocks around `node`, outermost first.
    fn enclosing_of<'a>(&self, tree: &Tree<'a>, node: Position) -> Vec<NoteName<'a>>;
    /// The span of the innermost block of statements or inline module around `node`.
    fn scope_of(tree: &Tree<'_>, node: Position) -> Option<ByteSpan>;
    /// Adds each leaf of `use_tree`, under the segments `prefix` its groups write.
    fn flatten<'a>(
        &self,
        tree: &Tree<'a>,
        use_tree: Position,
        prefix: &mut Vec<LexemeText<'a>>,
        use_node: Position,
        out: &mut Vec<WrittenNote<'a>>,
    );
    /// Calls `each` with the segments of the path at `path`, qualifiers first.
    fn segments_of<'a>(
        &self,
        tree: &Tree<'a>,
        path: Position,
        each: &mut impl FnMut(LexemeText<'a>),
    );
    /// The name a path segment writes; none for `<T as Trait>`.
    fn segment_of<'a>(&self, tree: &Tree<'a>, segment: Position) -> Option<LexemeText<'a>>;
    /// Extracts module declarations and written paths from `tree`.
    fn note_of<'a>(&self, tree: &Tree<'a>) -> Note<'a>;
}
