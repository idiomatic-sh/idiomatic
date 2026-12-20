//! The types of the `ruff_python_parser` adapter: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model::types::{AnnotatedDeclarations, BindingAnnotationTiming};
use crate::domain::model_lexical::types::EmbeddedSite;
use crate::domain::node::types::{ChildFields, StringSite, WalkBuffers, Wholeness};

use crate::domain::node::types::HostPositions;
use ruff_python_ast::token::{Token as RuffToken, Tokens};
use ruff_python_ast::{AnyNodeRef, ModExpression};
use ruff_python_parser::Parsed;
use ruff_text_size::TextRange;
use ryo_language::Count;
use ryo_language::DiagnosticCode;
use ryo_language::DiagnosticMetadata;
use ryo_language::DiagnosticPhase;
use ryo_language::EmbeddedMapping;
use ryo_language::Flag;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeImpact;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::types::FieldRequest;
use std::borrow::{Borrow, Cow};

/// How many nodes are open: zero outside the root.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Depth(pub usize);

/// A place among the bytes of the file, from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ByteIndex(pub usize);

/// A place among the tokens of the library, from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TokenIndex(pub usize);

/// The text the library reads for a file: the file's own bytes when they are UTF-8, or a copy with each byte that is not replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Readable<'a>(pub Cow<'a, str>);

/// Which kind of string an interpolation is in, the innermost one open: what the standard names it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Strings {
    /// An f-string, or none: a `FormattedValue`.
    Formatted,
    /// A t-string: an `Interpolation`.
    Template,
}

/// What `CPython`'s parser says where it refuses what the library reads without an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Said(pub String);

/// A place `CPython`'s parser refuses and what it says there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParserRefusal {
    /// Where.
    pub at: TextRange,
    /// What.
    pub said: Said,
    /// Diagnostic stage and tree impact.
    pub metadata: DiagnosticMetadata,
}

/// The text of one parser diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DiagnosticMessage(pub String);

impl From<&str> for DiagnosticMessage {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl From<String> for DiagnosticMessage {
    fn from(text: String) -> Self {
        Self(text)
    }
}

/// One parser-library syntax diagnostic, before byte-range normalization.
pub(super) struct SemanticSyntaxDiagnostic {
    /// The diagnostic text emitted by the parser.
    pub message: DiagnosticMessage,
    /// The parser-native source range.
    pub range: TextRange,
    /// Stable provider-owned classification code.
    pub code: DiagnosticCode,
    /// The parser or validation phase that owns this diagnostic.
    pub phase: DiagnosticPhase,
    /// Whether the diagnostic preserves usable syntax facts.
    pub impact: TreeImpact,
}

/// Whether a valid module-prefix future statement enables postponed annotations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FutureAnnotations(pub bool);

/// Whether the configured language version uses native deferred annotations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DeferredAnnotations(pub bool);

/// Whether an annotation sits under generic type parameters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct GenericScope(pub bool);

/// Whether the lexer's token ranges cover the source completely.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct LexicallyComplete(pub bool);

/// Whether a certified synthetic end-of-file error marks an unclosed delimiter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DelimiterEof(pub bool);

/// Whether every future directive seen so far is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct FutureValidity(pub bool);

/// Whether a token stream ends inside an open delimiter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct UnclosedDelimiter(pub bool);

/// A name bound in a scope; it hashes and compares as its text, so lookups by `&str` work.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct BoundName(pub String);

impl Borrow<str> for BoundName {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// A place among the fields the open nodes of a walk hand their children, from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FieldSlotIndex(pub usize);

/// A node the walk has opened and not closed yet.
#[derive(Clone, Copy, Debug)]
pub(super) struct OpenWalked<'t> {
    /// The node.
    pub node: AnyNodeRef<'t>,
    /// The id the walk gave it.
    pub at: Position,
    /// Where the fields of its children start among the walk's fields.
    pub from: FieldSlotIndex,
    /// The field of its next child, when its children open in the order the fields were read.
    pub next: FieldSlotIndex,
}

/// Per-walk source-order traversal state carried by `SyntaxRuffPythonParserReader` while writing
/// a module or embedded expression into the engine's node table.
pub(super) struct WalkState<'t> {
    /// The library's tokens, in the order of the file.
    pub tokens: &'t [RuffToken],
    /// The first token not written yet.
    pub next: TokenIndex,
    /// Where the last token written ends: the gap up to the next token is white space.
    pub written: Offset,
    /// Where each open node ends, the innermost last.
    pub ends: Vec<Offset>,
    /// The strings open, the innermost last: what an interpolation is named by.
    pub strings: Vec<Strings>,
    /// The library's tokens, to find a keyword in.
    pub parsed_tokens: &'t Tokens,
    /// Where `CPython` refuses what the library reads: what the adapter reports after the library's own errors.
    pub refused: Vec<ParserRefusal>,
    /// How long the file is.
    pub length: Offset,
    /// Whether the module postpones its annotations: the property the walk records on the module node.
    pub future_annotations: FutureAnnotations,
    /// Whether the module's annotations are postponed (the future import, or a stub): the timing property of the module node.
    pub annotations_deferred: Flag,
    /// Whether declarations without values bind names in this source.
    pub declarations: AnnotatedDeclarations,
    /// The parent of each id written so far; the root is its own.
    pub parents: Vec<Position>,
    /// Where the subtree of each id written so far ends; a node still open ends after itself.
    pub subtree_ends: Vec<Position>,
    /// The open nodes, the innermost last.
    pub open: Vec<OpenWalked<'t>>,
    /// Where the text being walked starts among the offsets the library gives: zero for a file, the start of the expression
    /// for a string read in place.
    pub origin: Offset,
    /// The node that holds the expression being walked, for the expression of a string; none for a file.
    pub host: Option<Position>,
    /// How many annotations are open: a string literal under one stands where the language writes a type.
    pub annotating: Depth,
    /// The string literals met.
    pub literals: Vec<StringSite>,
    /// The imported names met: the places of the aliases.
    pub imports: Vec<Position>,
    /// The fields the open nodes hand their children, one run for each open node.
    pub fields: ChildFields<'t>,
    /// Whether the caller requested grammar field codes on emitted tree elements.
    pub emit_fields: FieldRequest,
}

/// Decoded UTF-8 source text carried across syntax walking.
#[derive(Clone, Debug)]
pub(crate) struct DecodedSource<'a>(pub Cow<'a, str>);

/// A string the language reads as a type expression, parsed: the library's parse of it, the text its offsets are of, and where
/// its expression is in that text.
pub(super) struct ParsedString<'p> {
    /// The place of the string literal.
    pub host: Position,
    /// The parse (owned so its token stream can be dropped immediately after writing the segment).
    pub parsed: Parsed<ModExpression>,
    /// The text the parse's offsets are of: the text of the string's own tree when it is read in place, its decoded value
    /// otherwise.
    pub text: NameText<'p>,
    /// Where the expression starts in that text.
    pub start: Offset,
    /// Where it ends.
    pub end: Offset,
    /// How the segment's bytes map to the file's.
    pub mapping: EmbeddedMapping,
}

/// Completed multi-round embedded walk result returned after temporary walk buffers and token
/// streams of embedded expressions have been dropped.
pub(super) struct EmbeddedDone {
    /// Embedded expressions collected per round in reverse order (innermost round first).
    pub embedded_rounds: Vec<Vec<ModExpression>>,
    /// Total syntax nodes written across the module and all embedded segments.
    pub node_count: Count,
    /// Parent position of each syntax node, by node id.
    pub parents: Vec<Position>,
    /// Subtree end position of each syntax node, by node id.
    pub ends: Vec<Position>,
    /// Embedded segment descriptors in write order.
    pub segments: Vec<EmbeddedSite>,
    /// Whether the module postpones the evaluation of its annotations.
    pub annotations: BindingAnnotationTiming,
    /// What a declaration without a value does to its name.
    pub declarations: AnnotatedDeclarations,
    /// Syntax and lexical completeness of the walked file.
    pub completeness: Wholeness,
    /// Bounded reusable buffers to return to the caller after the visit.
    pub buffers: WalkBuffers,
}

/// The text the offsets of a string's nodes are of, and how its bytes map to the file's.
#[derive(Clone, Copy, Debug)]
pub(super) struct TextAround<'p> {
    /// The text.
    pub text: NameText<'p>,
    /// How its bytes map to the file's.
    pub mapping: EmbeddedMapping,
}

/// Module-prefix directives and diagnostics, checked before visiting declarations.
pub(super) struct FutureDirectives {
    /// Valid postponed annotation mode for this module.
    pub(super) annotations: FutureAnnotations,
    /// Invalid imports, appended after other semantic diagnostics.
    pub(super) errors: Vec<SemanticSyntaxDiagnostic>,
}
/// Immutable per-file inputs passed into `visit_parsed`.
pub(super) struct WalkInput<'a> {
    /// Raw source bytes.
    pub(super) text: ByteSlice<'a>,
    /// Python vs stub source kind.
    pub(super) source_kind: PythonSourceKind,
    /// Whether the caller requested grammar field codes on emitted tree elements.
    pub(super) emit_fields: FieldRequest,
}

/// Plain walk outputs and carried scratch buffers returned from `write_module`.
pub(super) struct ModuleWalkOutput {
    /// Open node end offsets carried through from `WalkBuffers`.
    pub(super) open_ends: Vec<Offset>,
    /// Parent position per module syntax node.
    pub(super) parents: Vec<Position>,
    /// Subtree end position per module syntax node.
    pub(super) subtree_ends: Vec<Position>,
    /// Parser refusals collected during the walk.
    pub(super) refused: Vec<ParserRefusal>,
    /// String literal sites discovered in the module.
    pub(super) literals: Vec<StringSite>,
    /// Imported alias positions discovered in the module.
    pub(super) imports: Vec<Position>,
    /// Reusable embedded-site scratch buffer.
    pub(super) segments: Vec<EmbeddedSite>,
    /// Reusable host-position scratch buffer.
    pub(super) hosts: HostPositions,
}
