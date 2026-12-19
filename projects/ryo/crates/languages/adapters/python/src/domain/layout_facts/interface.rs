//! The `layout_facts` concept's interface.

use super::types::{FileLines, LinePlace, LinkIndex};
use crate::domain::layout_facts::types::IndentationRegion;
use crate::domain::node::types::SyntaxFile;
use crate::domain::token_links::types::{Opener, Pairing, TokenAt, TokenLink};
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::author::types::SyntaxCompleteness;

/// The `layout_facts` concept interface.
pub(crate) trait LayoutFactsServicePort {
    /// The observer shared with each bound output.
    type Recorder: Instruments;
    /// Borrow the worker's selected observer.
    fn instruments(&self) -> &Self::Recorder;

    /// The tokens of the file's own tree, in the order of the file: the ids after its nodes. The white space between tokens is no
    /// token of the language's.
    fn tokens<'f>(&self, file: &SyntaxFile<'f>) -> impl Iterator<Item = TokenAt> + use<'f, Self>;

    /// Bind a destination for the duration of one request.
    type Scan<'a, Out: FnMut(TokenLink) + 'a>: From<(&'a Self, &'a mut Out)> + LayoutScanServicePort
    where
        Self: 'a;

    /// Writes into `index` what each token of the file is linked to, in one pass over its tokens: the links are the ones
    /// `token_links` hands, kept by token.
    fn link_index(&self, file: &SyntaxFile<'_>, stack: &mut Vec<Opener>, index: &mut LinkIndex);

    /// Returns the links whose source is the token `id`, in the order `token_links` hands them: the bracket around it, the
    /// token after it, and its closing bracket when it opens one. Three reads of the index.
    fn links_from(&self, index: &LinkIndex, id: Position) -> impl Iterator<Item = TokenLink>;

    /// Returns the links whose target is the token `id`, in the order `token_links` hands them: the token before it, its
    /// opening bracket when it closes one, and, when it opens a bracket, each token it is the innermost open bracket around. It
    /// steps over the brackets nested in it, so it reads the tokens directly in it and no other.
    fn links_to(&self, index: &LinkIndex, id: Position) -> impl Iterator<Item = TokenLink>;

    /// Where each line of the file starts, into `lines`.
    fn line_starts(&self, file: &SyntaxFile<'_>, lines: &mut FileLines);

    /// The line and the column of an offset the caller expects at or after line `near` (a 1-based line it already holds):
    /// the search starts there and doubles its step, so the nearer the offset, the fewer starts it compares. The answer is the
    /// same as `line_place` for any `near`.
    #[must_use = "returns a value that should be used by the caller"]
    fn line_place_near(&self, lines: &FileLines, offset: Offset, near: Count) -> LinePlace;

    /// The line and the column of an offset of the file.
    #[cfg(test)]
    #[must_use = "returns a value that should be used by the caller"]
    fn line_place(&self, lines: &FileLines, offset: Offset) -> LinePlace;

    /// The indentation regions of the file into `regions`, ordered by their ids: the module is the region of the root, and every
    /// `INDENT` token opens a region its `DEDENT` closes. Says whether the regions are whole: they are not when the lexer did not read
    /// every token, or when the indents and dedents do not pair.
    fn indent_regions(
        &self,
        file: &SyntaxFile<'_>,
        regions: &mut Vec<IndentationRegion>,
        open: &mut Vec<IndentationRegion>,
    ) -> SyntaxCompleteness;
}

/// A borrowed layout worker bound to one destination.
pub(crate) trait LayoutScanServicePort {
    /// Emits every link between the tokens of the file, in the order of the file: a token's next token, an opening bracket's
    /// matching closer, and the innermost open bracket around a token. Says whether the pairing held to the end: a token the lexer
    /// could not read or a bracket that closes nothing loses it from there on, and a bracket left open loses it at the end.
    fn token_links(&mut self, file: &SyntaxFile<'_>, stack: &mut Vec<Opener>) -> Pairing;
}
