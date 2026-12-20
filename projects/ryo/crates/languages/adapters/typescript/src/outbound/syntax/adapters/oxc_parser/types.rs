//! Worker storage and visit-local Oxc coordinates.
use crate::domain::nodes::types::Node;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use oxc_allocator::Allocator;

use oxc_span::Span;
use ryo_language::{NameText, Position};

/// Lexical interpretation of the bytes between a node's children.
#[derive(Clone, Copy, Debug)]
pub(super) enum Context {
    /// Use the parser category.
    Ordinary,
    /// A name may use a reserved word.
    Identifier,
    /// Element and attribute names.
    JsxName,
    /// Quoted attribute contents.
    JsxString,
    /// The import options keyword.
    ImportOptions,
}

/// A contiguous interval of source owned by one node, independent of the token count.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ownership {
    /// Exclusive byte boundary.
    pub(super) end: u32,
    /// Absolute position assigned on entry.
    pub(super) parent: Position,
    /// Node siblings preceding this interval.
    pub(super) preceding_nodes: u32,
    /// Grammar treatment of contained tokens.
    pub(super) context: Context,
}

/// Active ancestor during the visitor callbacks.
#[derive(Clone, Copy, Debug)]
pub(super) struct OpenNode {
    /// Normalized grammar node.
    pub(super) kind: Node,
    /// Open interval and sibling count.
    pub(super) owner: Ownership,
}

/// Parser allocations retained by one worker.
#[derive(Default)]
pub(crate) struct OxcBuffers {
    /// Parser storage retained between normal files.
    pub(super) allocator: Allocator,
    /// Unclosed ancestors, in root order.
    pub(super) open: Vec<OpenNode>,
    /// Consecutive ranges between child nodes in source order.
    pub(super) owners: Vec<Ownership>,
    /// Numbered position of each visible Oxc semantic node.
    pub(super) positions: Vec<Option<Position>>,
    /// Token siblings already projected for each parent.
    pub(super) token_counts: Vec<u32>,
}

impl Debug for OxcBuffers {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(OxcBuffers))
            .field(
                super::constants::DEBUG_FIELD_ALLOCATOR_CAPACITY,
                &self.allocator.capacity(),
            )
            .finish_non_exhaustive()
    }
}

/// Whether a `RegExp(...)` constructor call resolves to the global binding or a shadowed local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternOrigin {
    /// Unbound in file scope: refers to the global `RegExp` constructor.
    Global,
    /// Bound locally in file scope: checked only when refused.
    Local,
}

/// An element that may carry a regular-expression pattern: a pattern literal, or the string a call of `RegExp` takes first.
#[derive(Clone, Debug)]
pub(super) struct Carrier<'a> {
    /// The carrier's position in `FileColumns`.
    pub host: Position,
    /// The carrier's extent.
    pub span: Span,
    /// How the source writes the pattern.
    pub form: PatternForm,
    /// How the source writes the flags.
    pub flags: PatternFlags<'a>,
}

/// How the source writes a pattern.
#[derive(Clone, Copy, Debug)]
pub(super) enum PatternForm {
    /// Between the slashes of a pattern literal, at this extent.
    Literal(Span),
    /// As a string literal, the first argument of a call of `RegExp` with resolved global/local origin.
    Constructor(PatternOrigin),
    /// Not at all: the first argument of a call of `RegExp` is no string, and the carrier is the string its second argument is.
    Flags,
}

/// How far a carrier is read: a pattern the global constructor or a literal reads is written whole; any other is only checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PatternReach {
    /// Written whole: the flags, then the pattern's elements or the place and message of what the library refused.
    Read,
    /// Written only when the library refuses it: the flags, and the place and message of what it refused; never any element.
    Checked,
}

/// How the source writes the flags of a pattern.
#[derive(Clone, Copy, Debug)]
pub(super) enum PatternFlags<'a> {
    /// After the closing slash of a literal, at this extent.
    Bare(Span),
    /// As a string literal at this extent, with decoded text borrowed from `FileColumns`.
    Quoted(Span, NameText<'a>),
    /// Not at all: the call takes no second argument.
    Absent,
    /// As an argument the source does not settle.
    Unknown,
}
