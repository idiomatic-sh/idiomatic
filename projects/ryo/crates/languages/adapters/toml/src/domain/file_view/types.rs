//! The types of the `file_view` concept: the TOML language as the engine's walk and its fillers name it, the view of one walked
//! file the fillers read, and the buffers a worker keeps from file to file.

use crate::domain::model::types::TomlModel;
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSlice, ByteSpan, Count, FileId, FileTree, Offset};
use std::collections::HashMap;

/// The TOML language as the engine walks it, over the ports `P` its walk calls. Its fillers call no port, so a `fills!` item names
/// the language with none (`TomlWalk<(), I>`), and the same fillers serve the walk an edge composes over its ports.
#[derive(Debug)]
pub(crate) struct TomlWalk<P, I, D> {
    /// Dispatch for the relation items of this worker.
    pub(crate) fills: D,
    /// Bound file operations shared across visits.
    pub(crate) views: FileViews<I>,
    /// The ports the walk calls.
    pub(crate) ports: P,
}

/// A walked file's syntax: its file tree in place, and its text.
#[derive(Debug)]
pub(crate) struct TomlSyntax<'f, I> {
    /// The finished file tree.
    pub(crate) table: &'f FileTree<I>,
    /// The bytes of the file.
    pub(crate) text: ByteSlice<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
    /// What the library decoded of the file's tokens.
    pub(crate) decodings: &'f Decodings,
}
impl<I> Copy for TomlSyntax<'_, I> {}
impl<I> Clone for TomlSyntax<'_, I> {
    fn clone(&self) -> Self {
        *self
    }
}

/// One walked file as the fillers read it: its syntax in place, its model, and reusable line-start offsets.
#[derive(Debug)]
pub(crate) struct TomlFile<'f, V, I> {
    /// Borrowed file operations for computing the model on first demand.
    pub(crate) views: &'f V,
    /// The file tree and the text.
    pub(crate) syntax: TomlSyntax<'f, I>,
    /// The model, lent from the worker's buffers.
    pub(crate) model: &'f mut TomlModel,
    /// Reusable line-start offsets for `source_location` fills.
    pub(crate) line_starts: &'f mut Vec<Offset>,
    /// Whether the model has been worked out for this file.
    pub(crate) modelled: Modelled,
}

/// Materialized logical document model alongside the walked file's syntax view.
#[derive(Debug)]
pub(crate) struct ModelledFile<'a, I> {
    /// Built document model for the file.
    pub(crate) model: &'a TomlModel,
    /// Syntax view of the same file.
    pub(crate) syntax: TomlSyntax<'a, I>,
}
impl<I> Copy for ModelledFile<'_, I> {}
impl<I> Clone for ModelledFile<'_, I> {
    fn clone(&self) -> Self {
        *self
    }
}

/// Whether a file's model has been worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Modelled {
    /// It has.
    Done,
    /// It has not.
    Waiting,
}

/// Slice of source text as written in the walked TOML file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WrittenSlice<'a>(pub(crate) &'a str);

/// Slice of decoded text recorded for one TOML token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DecodedSlice<'a>(pub(crate) &'a str);

/// White space or text the parser could not read, met after a part of a key, written once the key goes on or is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeldSpace {
    /// What it is.
    pub(crate) kind: Kind,
    /// Where it starts.
    pub(crate) start: Offset,
    /// Where it ends.
    pub(crate) end: Offset,
}

/// Reusable text buffer for decoding tokens and scalars.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodeBuffer(pub(crate) String);

/// Reusable text buffer for formatting scalar digits without separators.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DigitBuffer(pub(crate) String);

/// Reusable traversal stacks and scratch text owned by `TomlScratch` and lent to the syntax adapter per file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ParserScratch {
    /// Open constructs tracked by the event writer.
    pub(crate) writer_open: Vec<Kind>,
    /// Trivia held after a key part until the key continues or closes.
    pub(crate) held: Vec<HeldSpace>,
    /// Open constructs tracked by the numbered tree sink.
    pub(crate) numbered_open: Vec<Kind>,
    /// Reusable text buffer for decoding tokens and scalars.
    pub(crate) decode_buf: DecodeBuffer,
    /// Reusable text buffer for formatting float digits without separators.
    pub(crate) digit_buf: DigitBuffer,
}

/// The buffers a worker keeps from file to file: refilled for each file, never reallocated.
#[derive(Debug, Default)]
pub(crate) struct TomlScratch {
    /// What the library decoded of the tokens of the file in hand.
    pub(crate) decodings: Decodings,
    /// The model's tables.
    pub(crate) model: TomlModel,
    /// Reusable line-start offsets for `source_location`.
    pub(crate) line_starts: Vec<Offset>,
    /// Reusable parser traversal buffers.
    pub(crate) parser: ParserScratch,
}

/// Byte bounds of one decoded token string inside `DecodedArena`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextSlice {
    /// Start byte offset in `DecodedArena`.
    pub(crate) start: Count,
    /// Exclusive end byte offset in `DecodedArena`.
    pub(crate) end: Count,
}

/// Contiguous arena holding all decoded token strings for one walked TOML file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodedArena(pub(crate) String);

/// What the library decoded of the tokens of the file in hand, by where each token is. It is kept beside the file tree, which holds
/// every token as it is written, so the text the engine reads of a token is what the file says and what the library decoded is
/// what a filler asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Decodings {
    /// Where each decoded token's text is in `text`, by the token's source span.
    pub(crate) places: HashMap<ByteSpan, TextSlice>,
    /// The decoded texts, one after another.
    pub(crate) text: DecodedArena,
}

/// Bound file-opening handle, created once for a linked provider.
#[derive(Debug)]
pub(crate) struct FileViews<I> {
    /// Reset the previous file's tables before building a document.
    pub(crate) model: crate::domain::model::service::ModelService<I>,
    /// Instruments supplied by the composition root.
    pub(crate) instruments: I,
}
