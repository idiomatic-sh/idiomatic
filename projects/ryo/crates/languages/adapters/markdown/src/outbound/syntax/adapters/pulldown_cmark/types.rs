//! The types of the `pulldown_cmark` adapter: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::syntax::types::Level;
use ryo_language::Count;
use ryo_language::Offset;

/// Whether the parser's text is the code of a code block, the indentation of a block of HTML, or text of the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Within {
    /// The lines of a code block.
    Code,
    /// The indentation before the first line of a block of HTML, which the parser gives as text of no length; the white space
    /// between the tokens is written for it.
    Indent,
    /// Anything else.
    Prose,
}

/// The bytes an event of the parser spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stretch {
    /// Where it starts.
    pub start: Count,
    /// Where it ends.
    pub end: Count,
}

/// Which of the open sections a heading, the end of a construct or the end of the file closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Closing {
    /// A heading `level` deep among the blocks of `depth` constructs: the sections among deeper constructs, and those among the same
    /// blocks whose headings are as deep or deeper.
    Heading {
        /// How many constructs are open around the heading.
        depth: Count,
        /// How deep the heading is.
        level: Level,
    },
    /// The end of the construct that `depth` constructs were open in: the sections among its blocks and deeper.
    Within(Count),
    /// The end of the file: every section.
    Every,
}

/// The place of a definition among those of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Passed(pub usize);

/// Per-visit cursor tracking the next link-reference definition and emitted token end offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WriteCursor {
    /// Index of the next link-reference definition not yet passed.
    pub passed: Passed,
    /// Byte offset where the last emitted token ended.
    pub end: Offset,
}

/// The part of a file's bytes that is UTF-8 text, which the library reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MarkdownText<'a>(pub &'a str);
