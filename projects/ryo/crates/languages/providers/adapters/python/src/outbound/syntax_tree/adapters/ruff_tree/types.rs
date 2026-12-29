//! Zero-copy node handles, typed identifiers, and worker scratch for `ruff_tree`.

use super::constants::{
    CHILD_SPANS_SOFT_CAP, KIND_ANNOTATION, KIND_CLASS, KIND_COMPREHENSION, KIND_EXCEPTION,
    KIND_FUNCTION, KIND_IMPORT, KIND_LOOP, KIND_PARAMETER, KIND_TYPE_ALIAS, KIND_TYPE_PARAM,
    KIND_VARIABLE, TARGET_RENDER_BUF_SOFT_CAP, TEXT_SCRATCH_SOFT_CAP, TOKEN_CSR_SOFT_CAP,
    TOKEN_MERGED_SOFT_CAP,
};
use super::passes::binding_target::{BindingTargetScratch, BindingTargetTable};
use super::passes::locate::LocateScratch;
use super::passes::semantic::PySemantic;
use super::passes::semantic_types::SemanticScratch;
use crate::domain::labels::types::Field;
use compact_str::CompactString;
use core::hash::{Hash, Hasher};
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

/// Compact 4-byte representation of [`AnnotationOrigin`] (`u32::MAX` = `Main`, `0..u32::MAX` = `SubAst`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PackedOrigin(pub(crate) u32);

impl PackedOrigin {
    /// Sentinel representing [`AnnotationOrigin::Main`].
    pub(crate) const MAIN: Self = Self(u32::MAX);

    /// Pack an [`AnnotationOrigin`] into 4 bytes.
    #[inline]
    pub(crate) fn from_origin(origin: AnnotationOrigin) -> Self {
        match origin {
            AnnotationOrigin::Main => Self::MAIN,
            AnnotationOrigin::SubAst(idx) => Self(u32::try_from(idx.0).unwrap_or(u32::MAX - 1)),
        }
    }

    /// Unpack back into [`AnnotationOrigin`].
    #[inline]
    pub(crate) fn unpack(self) -> AnnotationOrigin {
        if self.0 == u32::MAX {
            AnnotationOrigin::Main
        } else {
            AnnotationOrigin::SubAst(AnnotationIdx(usize::try_from(self.0).unwrap_or(0)))
        }
    }

    /// Dense monotonic sort key ordering `Main` (`0`) before `SubAst(i)` (`i + 1`).
    #[inline]
    pub(crate) const fn sort_key(self) -> u32 {
        self.0.wrapping_add(1)
    }
}

/// Collision-free compact 12-byte node span key pairing `PackedOrigin` with a raw AST `SpanKey`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScopedSpan {
    /// Owning main module or parsed annotation sub-AST.
    pub(crate) origin: PackedOrigin,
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

impl Drop for StringAnnotations {
    fn drop(&mut self) {
        for entry in self.entries.drain(..) {
            super::passes::dismantle::dismantle_mod_expr(entry.parsed.into_syntax());
        }
    }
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
    /// Pre-mapped vocabulary `KindBits` packed into the struct's existing alignment padding.
    pub(crate) kind: KindBits,
    /// Incoming ASDL field under `parent`.
    pub(crate) field: Field,
    /// Pre-encoded vocabulary field code.
    pub(crate) field_code: FieldCode,
    /// Active string interpolation context.
    pub(crate) strings: StringContext,
    /// Owning main module or parsed PEP 484 stringized annotation sub-AST.
    pub(crate) origin: AnnotationOrigin,
}

/// Compile-time guarantee that caching `kind: KindBits` on `PyNode` adds zero struct bytes.
const _: () = assert!(
    size_of::<PyNode<'_>>() == 56_usize,
    "PyNode must remain 56 bytes with kind packed into padding"
);

/// Bundled compile-time-known child descriptor avoiding dynamic `node_kind_bits`/`is_leaf` dispatch.
#[derive(Clone, Copy)]
pub(crate) struct KnownEmit<'ast> {
    /// Direct enclosing AST parent.
    pub(crate) parent_ast: AnyNodeRef<'ast>,
    /// Inherited string interpolation context.
    pub(crate) child_strings: StringContext,
    /// Owning main module or parsed PEP 484 stringized annotation.
    pub(crate) origin: AnnotationOrigin,
    /// Child AST reference.
    pub(crate) ast: AnyNodeRef<'ast>,
    /// Incoming ASDL field role under `parent_ast`.
    pub(crate) field: Field,
    /// Compile-time known vocabulary `KindBits`.
    pub(crate) kind: KindBits,
    /// Whether this child is guaranteed to be a terminal leaf.
    pub(crate) leaf: ryo_language::Flag,
}

impl<'ast> KnownEmit<'ast> {
    /// Materialize a `PyNode` directly from this pre-classified child descriptor.
    #[inline]
    pub(crate) fn into_py_node(self) -> PyNode<'ast> {
        PyNode {
            ast: self.ast,
            parent: ParentNode::Node(self.parent_ast),
            kind: self.kind,
            field: self.field,
            field_code: FieldCode::from(self.field),
            strings: self.child_strings,
            origin: self.origin,
        }
    }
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
impl Hash for PyNode<'_> {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        self.ast.kind().hash(state);
        self.ast.range().hash(state);
    }
}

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

/// Lexical scope ordinal inside a single file's scope arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScopeIdx(pub(crate) u32);

/// Symbol ordinal inside a single file's symbol arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SymbolIdx(pub(crate) u32);

/// Lexical nesting depth (`0` for module root).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScopeDepth(pub(crate) u32);

/// Count of binding reads or writes recorded for one symbol or definition site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AccessCount(pub(crate) u32);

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

impl TokenScratch {
    /// Construct an empty reusable token scratch set.
    pub(crate) const fn new() -> Self {
        Self {
            child_spans: Vec::new(),
            merged_spans: Vec::new(),
            csr_offsets: Vec::new(),
            csr_spans: Vec::new(),
        }
    }

    /// Clear all per-file token buffers and shrink oversized capacities back to bounded caps.
    pub(crate) fn reset_bounded(&mut self) {
        self.child_spans.clear();
        if self.child_spans.capacity() > CHILD_SPANS_SOFT_CAP {
            self.child_spans.shrink_to(CHILD_SPANS_SOFT_CAP);
        }
        self.merged_spans.clear();
        if self.merged_spans.capacity() > TOKEN_MERGED_SOFT_CAP {
            self.merged_spans.shrink_to(TOKEN_MERGED_SOFT_CAP);
        }
        self.csr_offsets.clear();
        if self.csr_offsets.capacity() > 257_usize {
            self.csr_offsets.shrink_to(257_usize);
        }
        self.csr_spans.clear();
        if self.csr_spans.capacity() > TOKEN_CSR_SOFT_CAP {
            self.csr_spans.shrink_to(TOKEN_CSR_SOFT_CAP);
        }
    }
}

/// Worker-local reusable parse, token-CSR, locate, and semantic scratch retained across Python files.
#[derive(Debug)]
pub(crate) struct RuffTreeStorage {
    /// Reusable per-file token CSR index and child-span buffers.
    pub(crate) token_scratch: TokenScratch,
    /// Reusable finalized Python semantic lookup tables.
    pub(crate) semantic: PySemantic,
    /// Reusable transient semantic-driver scratch buffers.
    pub(crate) semantic_scratch: SemanticScratch,
    /// Reusable finalized `SyntaxProperty::BindingTarget` lookup table.
    pub(crate) binding_targets: BindingTargetTable,
    /// Reusable transient build scratch for `BindingTargetTable`.
    pub(crate) binding_target_scratch: BindingTargetScratch,
    /// Reusable `'static` hash maps and stacks for `semantic_edge` node location.
    pub(crate) locate_scratch: LocateScratch,
    /// Reusable on-demand formatting scratch for `with_fact_bytes(BindingTarget)`.
    pub(crate) target_render_buf: Vec<u8>,
    /// Reusable worker-local UTF-8 scratch for `ExpressionKey`, `ConstantKey`, and `StringDecoded`.
    pub(crate) text_scratch: String,
}

impl RuffTreeStorage {
    /// Construct fresh worker-local storage with zero eager allocations.
    pub(crate) fn new() -> Self {
        Self {
            token_scratch: TokenScratch::new(),
            semantic: PySemantic::new_empty(),
            semantic_scratch: SemanticScratch::new(),
            binding_targets: BindingTargetTable::new_empty(),
            binding_target_scratch: BindingTargetScratch::new(),
            locate_scratch: LocateScratch::new(),
            target_render_buf: Vec::new(),
            text_scratch: String::new(),
        }
    }

    /// Clear all per-file buffers and enforce bounded retained capacity before opening a new file.
    pub(crate) fn reset_for_file(&mut self) {
        self.token_scratch.reset_bounded();
        self.semantic.reset_bounded();
        self.semantic_scratch.reset_bounded();
        self.binding_targets.reset_bounded();
        self.binding_target_scratch.reset_bounded();
        self.locate_scratch.reset_bounded();
        self.target_render_buf.clear();
        if self.target_render_buf.capacity() > TARGET_RENDER_BUF_SOFT_CAP {
            self.target_render_buf.shrink_to(TARGET_RENDER_BUF_SOFT_CAP);
        }
        self.text_scratch.clear();
        if self.text_scratch.capacity() > TEXT_SCRATCH_SOFT_CAP {
            self.text_scratch.shrink_to(TEXT_SCRATCH_SOFT_CAP);
        }
    }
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
    /// Worker-local reusable scratch buffers lent for the duration of this file walk.
    pub(super) storage: &'ast mut RuffTreeStorage,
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
    /// Worker-local reusable scratch buffers lent for this file walk.
    pub(crate) storage: &'ast mut RuffTreeStorage,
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
        match self.0.get(usize::from(u16::from(kind))) {
            Some(&interest) => interest,
            None => NodeInterest::Visit,
        }
    }
}
