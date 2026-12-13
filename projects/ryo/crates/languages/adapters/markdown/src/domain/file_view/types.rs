//! The types of the `file_view` concept: the Markdown language as the engine's walk and its fillers name it, the view of one walked
//! file the fillers read, and the buffers a worker keeps from file to file.

use crate::domain::model::types::Sections;
use crate::domain::syntax::types::{Kind, Level};
use ryo_language::{ByteSlice, Count, FileId, FileTree, Offset, SourcePath};
use std::collections::HashMap;

/// The Markdown language as the engine walks it, over the ports `P` its walk calls. Its fillers call no port, so a `fills!` item names
/// the language with none (`MarkdownWalk<(), I>`), and the same fillers serve the walk an edge composes over its ports.
#[derive(Debug)]
pub(crate) struct MarkdownWalk<P, I, D> {
    /// Dispatch for the relation items of this worker.
    pub(crate) fills: D,
    /// Bound file operations shared across visits.
    pub(crate) views: FileViews<I>,
    /// The ports the walk calls.
    pub(crate) ports: P,
}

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
#[derive(Debug)]
pub(crate) struct MarkdownSyntax<'f, I> {
    /// The finished file tree.
    pub(crate) table: &'f FileTree<I>,
    /// The bytes of the file.
    pub(crate) text: ByteSlice<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
    /// The file's repository-relative path, used to resolve relative link destinations.
    pub(crate) path: SourcePath<'f>,
    /// What the library decoded of the file's tokens.
    pub(crate) decodings: &'f Decodings,
}
impl<I> Copy for MarkdownSyntax<'_, I> {}
impl<I> Clone for MarkdownSyntax<'_, I> {
    fn clone(&self) -> Self {
        *self
    }
}

/// One walked file as the fillers read it: its syntax in place, its sections worked out on demand,
/// and reusable per-worker row, target-resolution, and line-start buffers.
#[derive(Debug)]
pub(crate) struct MarkdownFile<'f, V, I> {
    /// Borrowed file operations for computing the model on first demand.
    pub(crate) views: &'f V,
    /// The file tree and the text.
    pub(crate) syntax: MarkdownSyntax<'f, I>,
    /// The sections, lent from the worker's buffers.
    pub(crate) sections: &'f mut Sections,
    /// The text a filler builds for one row, lent from the worker's buffers.
    pub(crate) text: &'f mut RowText,
    /// Reusable joined path buffer for relative target normalization.
    pub(crate) target_joined: &'f mut JoinedTarget,
    /// Reusable segment range buffer for relative target normalization.
    pub(crate) target_parts: &'f mut Vec<TextSlice>,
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
    pub(crate) numbered_open: Vec<Kind>,
    /// Sorted link-reference definitions pointing into `definition_labels`.
    pub(crate) definitions: Vec<DefinitionRecord>,
    /// Concatenated link-reference definition labels for the current file.
    pub(crate) definition_labels: DefinitionLabels,
    /// Reusable text storage for the next marker's carried value.
    pub(crate) pending_text: PendingText,
    /// Whether `pending_text` currently holds a pending carried value.
    pub(crate) pending_state: PendingCarry,
}

/// The buffers a worker keeps from file to file: refilled for each file, never reallocated.
#[derive(Debug, Default)]
pub(crate) struct MarkdownScratch {
    /// What the library decoded of the tokens of the file in hand.
    pub(crate) decodings: Decodings,
    /// Reusable event-walking buffers for the parser adapter.
    pub(crate) walk: WalkBuffers,
    /// The sections.
    pub(crate) sections: Sections,
    /// The text a filler builds for one row.
    pub(crate) text: RowText,
    /// Reusable joined path buffer for relative target normalization.
    pub(crate) target_joined: JoinedTarget,
    /// Reusable segment range buffer for relative target normalization.
    pub(crate) target_parts: Vec<TextSlice>,
    /// Reusable line-start offsets for `source_location`.
    pub(crate) line_starts: Vec<Offset>,
}

/// What the library decoded of the tokens of the file in hand, by where each token is. It is kept beside the file tree, which holds
/// every token as it is written, so the text the engine reads of a token is what the file says and what the library decoded is
/// what a filler asks for.
#[derive(Debug, Default)]
pub(crate) struct Decodings {
    /// Where each decoded token's text is in `text`, by the token's first and last byte.
    pub(crate) places: HashMap<TokenSpan, TextSlice>,
    /// The decoded texts, one after another.
    pub(crate) text: DecodedTokenTexts,
}

/// Split borrows of a sectioned Markdown file: settled sections, syntax view, and reusable row buffers.
#[derive(Debug)]
pub(crate) struct SectionedFile<'a, I> {
    /// Settled document sections.
    pub(crate) sections: &'a Sections,
    /// Walked file syntax view.
    pub(crate) syntax: MarkdownSyntax<'a, I>,
    /// Reusable text buffer for row formatting.
    pub(crate) text: &'a mut RowText,
    /// Reusable joined path buffer for relative target normalization.
    pub(crate) target_joined: &'a mut JoinedTarget,
    /// Reusable segment range buffer for relative target normalization.
    pub(crate) target_parts: &'a mut Vec<TextSlice>,
}

/// Bound file-opening handle, created once for a linked provider.
#[derive(Debug)]
pub(crate) struct FileViews<I> {
    /// Instruments supplied by the composition root.
    pub(crate) instruments: I,
}
