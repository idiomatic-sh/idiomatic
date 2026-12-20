//! The types of the `layout_facts` concept: the line starts of a file and what each of its tokens is linked to.
use crate::domain::token_links::types::Pairing;
use ryo_language::ByteSpan;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::Position;
use std::ops::Deref;
use std::ops::DerefMut;

/// Where each line of a file starts, in order: the first line starts at zero, every other after a line feed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FileLines(pub Vec<Offset>);

/// A place in a file as an editor shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinePlace {
    /// The line, from one.
    pub line: Integer,
    /// The column: the bytes from the start of the line.
    pub column: Integer,
}

/// What each token of a file is linked to, by the token's place among the ids after the file's nodes: the answer to "the links
/// of this token" with no scan of the tokens. Made in one pass over the tokens; a place holds the position of no node where a
/// token has no such link, and where the id is no token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkIndex {
    /// The id of the first place: the file's node count.
    pub first: Position,
    /// The token after each token.
    pub next: Vec<Position>,
    /// The token before each token.
    pub previous: Vec<Position>,
    /// The closing bracket of each opening bracket that has one, and the opening bracket of each such closing bracket.
    pub pair: Vec<Position>,
    /// The innermost open bracket around each token.
    pub around: Vec<Position>,
    /// Whether the pairing of the brackets held to the end of the file.
    pub pairing: Pairing,
}

impl Default for LinkIndex {
    fn default() -> Self {
        Self {
            first: Position::from(0),
            next: Vec::new(),
            previous: Vec::new(),
            pair: Vec::new(),
            around: Vec::new(),
            pairing: Pairing::Whole,
        }
    }
}

/// One complete lexical region, or an open region held only on the private scan stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IndentationRegion {
    /// Original module or INDENT node identity.
    pub id: Position,
    /// Original enclosing region identity.
    pub parent: Position,
    /// Half-open lexical interval.
    pub span: ByteSpan,
    /// End of the raw indentation prefix at the start of the interval.
    pub indentation_end: Offset,
}

/// Selected layout facts collaborators retained by the worker.
#[derive(Debug)]
pub(super) struct LayoutFactsInputs<G, L> {
    /// Syntax node access selected by the provider.
    pub(super) nodes: G,
    /// Worker-bound token scanner.
    pub(super) links: L,
}

/// Reusable buffer of indentation regions.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct IndentationRegions(pub Vec<IndentationRegion>);

impl Deref for IndentationRegions {
    type Target = Vec<IndentationRegion>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for IndentationRegions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
