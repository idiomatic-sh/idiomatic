//! The types of the `file_view` concept: the Markdown language as the engine's walk and its fillers name it, the view of one walked
//! file the fillers read, and the buffers a worker keeps from file to file.

use crate::domain::model::types::Sections;
use crate::domain::syntax::types::{Kind, Level};
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::{ChildOrdinal, Count, Position};
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

/// Reusable text buffer formatted by relation fillers for one row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RowText(pub(crate) String);

/// Reusable joined path buffer for relative link target normalization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct JoinedTarget(pub(crate) String);

/// Concatenated decoded token texts for one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodedTokenTexts(pub(crate) String);

/// Concatenated link-reference definition labels for one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DefinitionLabels(pub(crate) String);

/// Reusable text buffer for the next marker's carried value (link target, footnote label, heading depth).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PendingText(pub(crate) String);

/// Whether `PendingText` currently holds a carried marker value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PendingCarry {
    /// No carried value is pending.
    #[default]
    Empty,
    /// `pending_text` holds a carried value for the next non-whitespace markup token.
    Carrying,
}

/// Byte slice `[start..end)` within a reusable text buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextSlice {
    /// Inclusive start byte index.
    pub(crate) start: Count,
    /// Exclusive end byte index.
    pub(crate) end: Count,
}

/// Reusable segment-slice buffer for relative link target normalization.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextSlices(pub(crate) Vec<TextSlice>);

impl Deref for TextSlices {
    type Target = Vec<TextSlice>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for TextSlices {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Whether the parser recorded a decoded spelling for a Markdown element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkdownDecodedText<'f> {
    /// Parser recorded a decoded spelling for this element.
    Recorded(NameText<'f>),
    /// No decoded spelling was recorded for this element.
    Unrecorded,
}

/// Carried text on the first markup marker of a Markdown construct, if present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkerName<'f> {
    /// Construct carries this marker text.
    Named(NameText<'f>),
    /// Construct has no carried marker text.
    Unnamed,
}

/// Heading depth of a Markdown element, if it is a heading with a valid depth marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeadingLevel {
    /// Element is a heading of this depth.
    Level(Level),
    /// Element is not a heading or lacks a valid depth marker.
    NotHeading,
}

/// Byte span of a decoded token used as a lookup key in `Decodings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TokenSpan {
    /// Inclusive start offset of the token.
    pub(crate) start: Offset,
    /// Exclusive end offset of the token.
    pub(crate) end: Offset,
}

/// One open heading section tracked while walking `pulldown-cmark` events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenSection {
    /// Heading depth of the section.
    pub(crate) level: Level,
    /// Construct nesting depth at which the section opened.
    pub(crate) depth: Count,
}

/// One sorted link-reference definition recorded from the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DefinitionRecord {
    /// Start offset of the definition in the source file.
    pub(crate) start: Offset,
    /// End offset of the definition in the source file.
    pub(crate) end: Offset,
    /// Label slice within `WalkBuffers::definition_labels`.
    pub(crate) label: TextSlice,
}

/// A walked file's syntax: its file tree in place, its bytes, its file id, its path, and decoded token texts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MarkdownSyntax<'f> {
    /// The finished file tree.
    pub(crate) table: &'f FileColumns,
    /// The bytes of the file.
    pub(crate) text: ByteSlice<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
    /// The file's repository-relative path, used to resolve relative link destinations.
    pub(crate) path: SourcePath<'f>,
    /// What the library decoded of the file's tokens.
    pub(crate) decodings: &'f Decodings,
}

/// One walked file as the fillers read it: its syntax in place, its sections worked out on demand,
/// and reusable per-worker row, target-resolution, and line-start buffers.
#[derive(Debug)]
pub(crate) struct MarkdownFile<'f> {
    /// The file tree and the text.
    pub(crate) syntax: MarkdownSyntax<'f>,
    /// The sections, lent from the worker's buffers.
    pub(crate) sections: &'f mut Sections,
    /// The text a filler builds for one row, lent from the worker's buffers.
    pub(crate) text: &'f mut RowText,
    /// Reusable joined path buffer for relative target normalization.
    pub(crate) target_joined: &'f mut JoinedTarget,
    /// Reusable segment range buffer for relative target normalization.
    pub(crate) target_parts: &'f mut TextSlices,
    /// Reusable line-start offsets for `source_location`, lent from the worker's buffers.
    pub(crate) line_starts: &'f mut Vec<Offset>,
    /// Whether the sections have been worked out for this file.
    pub(crate) modelled: Modelled,
}

/// Whether a file's sections have been worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Modelled {
    /// They have.
    Done,
    /// They have not.
    Waiting,
}

/// Reusable event-walking buffers retained across files by `MarkdownScratch`.
#[derive(Debug, Default)]
pub(crate) struct WalkBuffers {
    /// Stack of open constructs held while traversing `pulldown-cmark` events.
    pub(crate) open: Vec<Kind>,
    /// Stack of open sections held while traversing events.
    pub(crate) sections: Vec<OpenSection>,
    /// Stack of open constructs held by the numbered tree writer for field classification.
    pub(crate) numbered_open: Vec<Container>,
    /// Contiguous lexical stream from the pull parser, only for a requested suffix.
    pub(crate) lexemes: Vec<Lexeme>,
    /// Sorted link-reference definitions pointing into `definition_labels`.
    pub(crate) definitions: Vec<DefinitionRecord>,
    /// Concatenated link-reference definition labels for the current file.
    pub(crate) definition_labels: DefinitionLabels,
    /// Reusable text storage for the next marker's carried value.
    pub(crate) pending_text: PendingText,
    /// Whether `pending_text` currently holds a pending carried value.
    pub(crate) pending_state: PendingCarry,
}

/// Decodings and event stacks reused by the worker's syntax reader.
#[derive(Debug, Default)]
pub(crate) struct ParserScratch {
    /// What the library decoded of the tokens of the file in hand.
    pub(crate) decodings: Decodings,
    /// Reusable event-walking buffers for the parser adapter.
    pub(crate) walk: WalkBuffers,
}

/// The buffers a worker keeps from file to file: refilled for each file, never reallocated.
#[derive(Debug, Default)]
pub(crate) struct MarkdownScratch {
    /// Buffers lent only to the bound parser.
    pub(crate) parser: ParserScratch,
    /// The sections.
    pub(crate) sections: Sections,
    /// The text a filler builds for one row.
    pub(crate) text: RowText,
    /// Reusable joined path buffer for relative target normalization.
    pub(crate) target_joined: JoinedTarget,
    /// Reusable segment range buffer for relative target normalization.
    pub(crate) target_parts: TextSlices,
    /// Reusable line-start offsets for `source_location`.
    pub(crate) line_starts: Vec<Offset>,
}

/// What the library decoded of the tokens of the file in hand, by where each token is. It is kept beside the file tree, which holds
/// every token as it is written, so the text the engine reads of a token is what the file says and what the library decoded is
/// what a filler asks for.
#[derive(Debug, Default)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub(crate) struct Decodings {
    /// Where each decoded token's text is in `text`, by the token's first and last byte.
    pub(crate) places: HashMap<TokenSpan, TextSlice>,
    /// The decoded texts, one after another.
    pub(crate) text: DecodedTokenTexts,
}

/// Split borrows of a sectioned Markdown file: settled sections, syntax view, and reusable row buffers.
#[derive(Debug)]
pub(crate) struct SectionedFile<'a> {
    /// Settled document sections.
    pub(crate) sections: &'a Sections,
    /// Walked file syntax view.
    pub(crate) syntax: MarkdownSyntax<'a>,
    /// Reusable text buffer for row formatting.
    pub(crate) text: &'a mut RowText,
    /// Reusable joined path buffer for relative target normalization.
    pub(crate) target_joined: &'a mut JoinedTarget,
    /// Reusable segment range buffer for relative target normalization.
    pub(crate) target_parts: &'a mut TextSlices,
}

/// Collaborators retained by a view worker between files.
#[derive(Clone, Debug)]
pub(super) struct ViewPorts<C, T, D> {
    /// Worker dictionary operations.
    pub(super) dictionaries: D,
    /// The worker's encoding for node and owner columns.
    pub(super) node_id: C,
    /// Worker-bound targets operations.
    pub(super) targets: T,
}

/// Active grammar parent and the mixed child slot to assign next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Container {
    /// Parent grammar role.
    pub(crate) kind: Kind,
    /// Preorder node position.
    pub(crate) id: Position,
    /// Number of preceding children.
    pub(crate) next: ChildOrdinal,
}

/// A parser leaf. Each leaf starts at the previous end, including empty recovery tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lexeme {
    /// Containing node.
    pub(crate) parent: Position,
    /// Slot among nodes and tokens.
    pub(crate) ordinal: ChildOrdinal,
    /// Parent grammar role for field selection.
    pub(crate) container: Kind,
    /// Leaf grammar role.
    pub(crate) kind: Kind,
    /// Exclusive byte boundary.
    pub(crate) end: Offset,
}
