//! The types of the `file_view` concept: the JSON language as the engine's walk and its fillers
//! name it, the view of one walked file the fillers read, and the buffers a worker keeps from file
//! to file.

use crate::domain::model::types::JsonModel;
use crate::domain::syntax::types::Kind;
use ryo_language::{ByteSlice, Count, FileId, FileTree, Offset};
use std::collections::HashMap;

/// The JSON language as the engine walks it, over the ports `P` its walk calls. Its fillers call
/// no port, so a `fills!` item names the language with none (`JsonWalk<(), I>`), and the same fillers
/// serve the walk an edge composes over its ports.
#[derive(Debug)]
pub(crate) struct JsonWalk<P, I, D> {
    /// Dispatch for the relation items of this worker.
    pub(crate) fills: D,
    /// Bound file operations shared across visits.
    pub(crate) views: FileViews<I>,
    /// The ports the walk calls.
    pub(crate) ports: P,
}

/// Text slice belonging to one syntax element or source span.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ElementText<'f>(pub(crate) &'f str);

/// Decoded string text produced by the JSON parser for one string token.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodedString<'f>(pub(crate) &'f str);

/// Reusable contiguous UTF-8 buffer storing decoded token strings for one walked file.
#[derive(Debug, Default)]
pub(crate) struct DecodedStringArena(pub(crate) String);

/// Start and end byte offsets identifying a decoded token span.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ByteBounds {
    /// Inclusive start byte offset.
    pub(crate) start: Offset,
    /// Exclusive end byte offset.
    pub(crate) end: Offset,
}

/// Start and end byte indices inside the concatenated decoded-text buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TextSliceBounds {
    /// Inclusive start index in `Decodings::text`.
    pub(crate) from: Count,
    /// Exclusive end index in `Decodings::text`.
    pub(crate) to: Count,
}

/// What the library decoded of the tokens of the file in hand, by where each token is. It is kept
/// beside the file tree, which holds every token as it is written, so the text the engine reads of
/// a token is what the file says and what the library decoded is what a filler asks for.
#[derive(Debug, Default)]
pub(crate) struct Decodings {
    /// Where each decoded token's text is in `text`, by the token's first and last byte.
    pub(crate) places: HashMap<ByteBounds, TextSliceBounds>,
    /// The decoded texts, one after another.
    pub(crate) text: DecodedStringArena,
}

/// Whether an open object member has already written its leading name string token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemberNaming {
    /// No member name token has been written yet.
    Unnamed,
    /// The member's name string token has already been written.
    Named,
}

/// An open syntax construct tracked on the reusable parser-walk stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OpenConstruct {
    /// What construct is open.
    pub(crate) kind: Kind,
    /// Whether its first string, the name of a member, has been written.
    pub(crate) named: MemberNaming,
}

/// A walked file's syntax: its finished file tree in place, its bytes, its file id, and decoded strings.
#[derive(Debug)]
pub(crate) struct JsonSyntax<'f, I> {
    /// The finished file tree.
    pub(crate) table: &'f FileTree<I>,
    /// The bytes of the file.
    pub(crate) text: ByteSlice<'f>,
    /// The number the run gave the file.
    pub(crate) file: FileId,
    /// What the library decoded of the file's tokens.
    pub(crate) decodings: &'f Decodings,
}
impl<I> Copy for JsonSyntax<'_, I> {}
impl<I> Clone for JsonSyntax<'_, I> {
    fn clone(&self) -> Self {
        *self
    }
}

/// One walked file as the fillers read it: its syntax in place, and its model, worked out by the
/// first fill that needs it.
#[derive(Debug)]
pub(crate) struct JsonFile<'f, V, I> {
    /// Borrowed operations for computing the model only if a filler asks for it.
    pub(crate) views: &'f V,
    /// The file tree and the text.
    pub(crate) syntax: JsonSyntax<'f, I>,
    /// The model, lent from the worker's buffers.
    pub(crate) model: &'f mut JsonModel,
    /// Whether the model has been worked out for this file.
    pub(crate) modelled: Modelled,
}

/// Independent immutable view returned once the file's container model has been populated.
#[derive(Debug)]
pub(crate) struct ModelledFile<'a, I> {
    /// The populated container-ordinal model.
    pub(crate) model: &'a JsonModel,
    /// The walked syntax view.
    pub(crate) syntax: JsonSyntax<'a, I>,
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

/// The buffers a worker keeps from file to file: refilled for each file, never reallocated.
#[derive(Debug, Default)]
pub(crate) struct JsonScratch {
    /// What the library decoded of the tokens of the file in hand.
    pub(crate) decodings: Decodings,
    /// Reusable stack of open constructs used during syntax walking.
    pub(crate) open: Vec<OpenConstruct>,
    /// The model's reusable ordinal and line-start tables.
    pub(crate) model: JsonModel,
}

/// Bound file-opening handle, created once for a linked provider.
#[derive(Debug)]
pub(crate) struct FileViews<I> {
    /// Instruments supplied by the composition root.
    pub(crate) instruments: I,
}
