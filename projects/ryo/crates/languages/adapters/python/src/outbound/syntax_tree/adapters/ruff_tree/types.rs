//! Zero-copy node handles, typed identifiers, and worker scratch for `ruff_tree`.

use super::constants::{
    KIND_ANNOTATION, KIND_CLASS, KIND_COMPREHENSION, KIND_EXCEPTION, KIND_FUNCTION, KIND_IMPORT,
    KIND_LOOP, KIND_PARAMETER, KIND_TYPE_ALIAS, KIND_TYPE_PARAM, KIND_VARIABLE,
};
use crate::domain::labels::types::Field;
use compact_str::CompactString;
use ruff_python_ast::{AnyNodeRef, Mod, ModExpression, PythonVersion};
use ruff_python_parser::Parsed;
use ruff_text_size::{Ranged as _, TextRange};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeInterest};
use ryo_language::{ByteSpan, FieldCode, KindBits, Offset};

/// Enclosing parent pointer for context-sensitive Python field assignment.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ParentNode<'ast> {
    /// Outermost module root has no parent.
    Root,
    /// Direct enclosing AST node.
    Node(AnyNodeRef<'ast>),
}

/// Active interpolation string context inherited by descendants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum StringContext {
    /// Ordinary code or f-string (`FormattedValue`).
    Formatted,
    /// Template string (`Interpolation`).
    Template,
}

/// Ordinal into the per-file PEP 484 parsed stringized-annotation table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct AnnotationIdx(pub(crate) usize);

/// Which parsed AST owns a `PyNode`: the main file module or a parsed PEP 484 string annotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AnnotationOrigin {
    /// Node belongs to the main parsed Python module.
    Main,
    /// Node belongs to parsed stringized annotation `AnnotationIdx`.
    SubAst(AnnotationIdx),
}

/// Collision-free node span key pairing `AnnotationOrigin` with a raw AST `SpanKey`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScopedSpan {
    /// Owning main module or parsed annotation sub-AST.
    pub(crate) origin: AnnotationOrigin,
    /// Raw byte span within that parsed tree's source buffer.
    pub(crate) span: SpanKey,
}

/// Owned decoded Python expression text for an escaped or concatenated PEP 484 annotation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DecodedAnnotationText(pub(crate) Box<str>);

/// Source-text backing for one parsed PEP 484 stringized annotation.
pub(crate) enum AnnotationSource {
    /// Parsed directly from the main file slice; every `TextRange` is an exact main-file byte offset.
    Direct,
    /// Parsed from a decoded/unescaped string; every node reports `outer_span` in the main file.
    Decoded {
        /// Decoded Python expression text.
        text: DecodedAnnotationText,
        /// Enclosing string literal span in the main file.
        outer_span: ByteSpan,
    },
}

/// One parsed PEP 484 stringized annotation sub-AST owned for the duration of a file walk.
pub(crate) struct ParsedAnnotation {
    /// Parsed expression AST and pre-lexed tokens for this annotation.
    pub(crate) parsed: Parsed<ModExpression>,
    /// Direct main-file slice vs decoded buffer + outer span mapping.
    pub(crate) source: AnnotationSource,
    /// Enclosing tree origin (`Main` or outer `SubAst`) owning the enclosing string literal.
    pub(crate) parent_origin: AnnotationOrigin,
    /// Raw byte span of the enclosing string literal within `parent_origin`.
    pub(crate) parent_span: ByteSpan,
}

/// Per-file table of parsed PEP 484 stringized annotation sub-ASTs.
pub(crate) struct StringAnnotations {
    /// Owned parsed annotation sub-ASTs in discovery order.
    pub(crate) entries: Vec<ParsedAnnotation>,
    /// Lookup from enclosing string literal's `(origin, raw_span)` to its parsed sub-AST index.
    pub(crate) by_span: FxHashMap<ScopedSpan, AnnotationIdx>,
    /// Top-level main-file annotation indices sorted by `(parent_span.start, parent_span.end)`.
    pub(crate) main_roots: Vec<AnnotationIdx>,
    /// Nested child annotation indices per `AnnotationIdx::0`, each sorted by `(parent_span.start, parent_span.end)`.
    pub(crate) sub_children: Vec<Vec<AnnotationIdx>>,
}

/// Outcome of looking up a parsed PEP 484 stringized annotation for a string literal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnnotationLookup {
    /// String literal is not a parsed PEP 484 stringized annotation.
    Absent,
    /// String literal parsed into sub-AST entry `AnnotationIdx`.
    Found(AnnotationIdx),
}

/// Zero-copy borrowed handle into a live `ruff_python_parser::Parsed<Mod>`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PyNode<'ast> {
    /// Borrowed native Ruff AST node reference.
    pub(crate) ast: AnyNodeRef<'ast>,
    /// Enclosing parent node for context-dependent field roles (`Arguments`, `ParameterWithDefault`).
    pub(crate) parent: ParentNode<'ast>,
    /// Incoming ASDL field under `parent`.
    pub(crate) field: Field,
    /// Pre-encoded vocabulary field code.
    pub(crate) field_code: FieldCode,
    /// Active string interpolation context.
    pub(crate) strings: StringContext,
    /// Owning main module or parsed PEP 484 stringized annotation sub-AST.
    pub(crate) origin: AnnotationOrigin,
}

impl PartialEq for PyNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.origin == other.origin
            && self.ast.kind() == other.ast.kind()
            && self.ast.range() == other.ast.range()
            && self.field == other.field
            && self.strings == other.strings
    }
}

impl Eq for PyNode<'_> {}

/// Validated or byte-length-preserving repaired UTF-8 source text for one file.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SourceText<'ast>(pub(crate) &'ast str);

/// Compact `(start, end)` byte-span map key for lazy per-file tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SpanKey {
    /// Inclusive byte start offset.
    pub(crate) start: Offset,
    /// Exclusive byte end offset.
    pub(crate) end: Offset,
}

impl From<ByteSpan> for SpanKey {
    fn from(span: ByteSpan) -> Self {
        Self {
            start: span.start,
            end: span.end,
        }
    }
}

impl From<TextRange> for SpanKey {
    fn from(range: TextRange) -> Self {
        Self {
            start: Offset::from(range.start().to_u32()),
            end: Offset::from(range.end().to_u32()),
        }
    }
}

/// Owned qualified dotted Python name (e.g. `os.path.join` or `builtins.len`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct QualifiedText(pub(crate) CompactString);

/// Borrowed Python identifier slice passed to scope lookup helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IdentSlice<'a>(pub(crate) &'a str);

/// Reusable buffer accumulating a canonical structural expression key.
#[derive(Debug)]
pub(crate) struct KeyBuffer(pub(crate) String);

/// Lexical scope ordinal inside a single file's scope arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScopeIdx(pub(crate) usize);

/// Symbol ordinal inside a single file's symbol arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SymbolIdx(pub(crate) usize);

/// Lexical nesting depth (`0` for module root).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScopeDepth(pub(crate) i64);

/// Count of binding reads or writes recorded for one symbol or definition site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AccessCount(pub(crate) i64);

/// Canonical declaration kind assigned to a Python lexical symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeclKind {
    /// Function or async function definition.
    Function,
    /// Class definition.
    Class,
    /// Import or from-import binding.
    Import,
    /// Ordinary variable or walrus target.
    Variable,
    /// Bare annotation-only declaration (`x: T`).
    Annotation,
    /// PEP 695 `type X = ...` alias.
    TypeAlias,
    /// Loop iteration target (`for x in ...`).
    Loop,
    /// Exception handler target (`except E as x`).
    Exception,
    /// PEP 695 type parameter (`def f[T]`).
    TypeParam,
    /// Function or lambda parameter.
    Parameter,
    /// Comprehension target (`[x for x in ...]`).
    Comprehension,
}

impl From<DeclKind> for &'static str {
    fn from(kind: DeclKind) -> Self {
        match kind {
            DeclKind::Function => KIND_FUNCTION,
            DeclKind::Class => KIND_CLASS,
            DeclKind::Import => KIND_IMPORT,
            DeclKind::Variable => KIND_VARIABLE,
            DeclKind::Annotation => KIND_ANNOTATION,
            DeclKind::TypeAlias => KIND_TYPE_ALIAS,
            DeclKind::Loop => KIND_LOOP,
            DeclKind::Exception => KIND_EXCEPTION,
            DeclKind::TypeParam => KIND_TYPE_PARAM,
            DeclKind::Parameter => KIND_PARAMETER,
            DeclKind::Comprehension => KIND_COMPREHENSION,
        }
    }
}

/// Precomputed per-file token presence, consecutive-significant adjacency, and guaranteed-absent AST kind bitsets.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TokenKindMasks {
    /// Lexical token kinds present anywhere in the file or its parsed string annotations.
    pub(crate) present: KindMask,
    /// Lexical token kinds appearing in two consecutive non-trivia token positions (or any trivia kind).
    pub(crate) adjacent: KindMask,
    /// AST node kinds guaranteed absent because their mandatory lexical keyword/punctuator token never appears.
    pub(crate) absent_nodes: KindMask,
}

/// Inline cached token span and raw token index for zero-indirection sparse lookup.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MaskedTokenSpan {
    /// Inclusive UTF-8 start byte offset.
    pub(crate) start: u32,
    /// Exclusive UTF-8 end byte offset.
    pub(crate) end: u32,
    /// Pre-mapped vocabulary `KindBits`.
    pub(crate) kind: KindBits,
    /// Whether this token is lexical trivia (`Comment` or `NonLogicalNewline`).
    pub(crate) is_trivia: ryo_language::Flag,
}

/// Reusable zero-alloc scratch buffers for `push_node_tokens` on one parsed Python file.
#[derive(Debug)]
pub(crate) struct TokenScratch {
    /// Sorted non-empty child byte spans.
    pub(crate) child_spans: Vec<ByteSpan>,
    /// Reusable buffer for merging multi-kind spans queried from the canonical CSR index.
    pub(crate) merged_spans: Vec<MaskedTokenSpan>,
    /// CSR offsets `[kind]..[kind+1]` into `csr_spans` for kinds `0..256` (empty until built).
    pub(crate) csr_offsets: Vec<u32>,
    /// Single-pass per-kind sorted token spans indexed by `csr_offsets`.
    pub(crate) csr_spans: Vec<MaskedTokenSpan>,
}

/// Worker-local reusable parse scratch retained across Python files.
#[derive(Debug)]
pub(crate) struct RuffTreeStorage {
    /// Reusable non-empty child byte-span buffer cleared between files.
    pub(crate) child_spans: Vec<ByteSpan>,
}

/// Classification of an input path for `ruff_tree`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ManifestFileKind {
    /// Standard Python package manifest (`pyproject.toml`).
    PyProject,
    /// Ordinary Python source or stub file.
    PythonSource,
}

/// Validation outcome for a Python `pyproject.toml` package manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ManifestDiagnostic {
    /// Manifest is valid or the file is ordinary Python source.
    Valid,
    /// Manifest failed TOML parsing or PEP 621 schema validation at this byte span.
    Invalid(ByteSpan),
}

/// Per-file parse data passed to `SyntaxTreeViewServicePort::view`.
pub(super) struct RuffViewSpec<'ast> {
    /// Borrowed parsed module and pre-lexed token slice.
    pub(super) parsed: &'ast Parsed<Mod>,
    /// Borrowed table of parsed PEP 484 stringized annotation sub-ASTs.
    pub(super) annotations: &'ast StringAnnotations,
    /// Validated UTF-8 (or byte-length-preserving repaired) source text.
    pub(super) source: SourceText<'ast>,
    /// Source byte length for root span.
    pub(super) source_len: Offset,
    /// Ruff Python dialect (`PySourceType::Python` or `PySourceType::Stub`).
    pub(super) source_type: ruff_python_ast::PySourceType,
    /// Configured Python target version for semantic builtin resolution.
    pub(super) target_version: PythonVersion,
    /// Validation error span when this file is an invalid `pyproject.toml` manifest.
    pub(super) manifest_error: ManifestDiagnostic,
}

/// Borrowed inputs assembled by `RuffTreeSessionService` to construct one `RuffTreeReader`.
pub(crate) struct RuffTreeInput<'ast, I, G> {
    /// Borrowed parsed module and pre-lexed token slice.
    pub(crate) parsed: &'ast Parsed<Mod>,
    /// Borrowed table of parsed PEP 484 stringized annotation sub-ASTs.
    pub(crate) annotations: &'ast StringAnnotations,
    /// Validated UTF-8 (or byte-length-preserving repaired) source text.
    pub(crate) source: SourceText<'ast>,
    /// Source byte length for root span.
    pub(crate) source_len: Offset,
    /// Ruff Python dialect (`PySourceType::Python` or `PySourceType::Stub`).
    pub(crate) source_type: ruff_python_ast::PySourceType,
    /// Configured Python target version for semantic builtin resolution.
    pub(crate) target_version: PythonVersion,
    /// Validation error span when this file is an invalid `pyproject.toml` manifest.
    pub(crate) manifest_error: ManifestDiagnostic,
    /// Field-code encoder injected by the adapter.
    pub(crate) nodes: &'ast G,
    /// Exclusive measurement kit injected by the adapter.
    pub(crate) instruments: &'ast I,
}

/// Failure while extracting a node-local Python language fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FactMiss {
    /// Property is valid for Python generally but does not apply to this node.
    Inapplicable,
    /// Numeric value exceeds the query integer domain.
    Overflow,
}

/// Outcome of inspecting a borrowed UTF-8 fact value without heap allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FactBytesLookup<R> {
    /// Node does not carry a text value for this property.
    Absent,
    /// Callback executed on the borrowed UTF-8 bytes and produced `R`.
    Found(R),
}

/// Dense per-kind interest table for zero-overhead preorder pruning in `RuffPreorderWalkService`.
#[derive(Clone, Copy)]
pub(crate) struct PyInterestTable(pub(crate) [NodeInterest; 256]);

impl PyInterestTable {
    /// Build a dense per-kind interest table for one preorder walk.
    #[inline]
    pub(crate) fn from_fn(mut interest: impl FnMut(KindBits) -> NodeInterest) -> Self {
        let mut table = [NodeInterest::Visit; 256];
        for (raw, slot) in table.iter_mut().enumerate() {
            *slot = interest(KindBits(u16::try_from(raw).unwrap_or(u16::MAX)));
        }
        Self(table)
    }

    /// Look up the precomputed `NodeInterest` for a Python `KindBits`.
    #[inline]
    pub(crate) fn get(&self, kind: KindBits) -> NodeInterest {
        self.0
            .get(usize::from(u16::from(kind)))
            .copied()
            .unwrap_or(NodeInterest::Visit)
    }
}
