//! Zero-copy node handles, typed identifiers, and plain value records for `ruff_tree`.

use super::constants::{
    KIND_ANNOTATION, KIND_CLASS, KIND_COMPREHENSION, KIND_EXCEPTION, KIND_FUNCTION, KIND_IMPORT,
    KIND_LOOP, KIND_PARAMETER, KIND_TYPE_ALIAS, KIND_TYPE_PARAM, KIND_VARIABLE,
};
use crate::domain::labels::types::Field;
use compact_str::CompactString;
use core::cmp::Ordering;
use core::hash::{Hash, Hasher};
use ruff_python_ast::AnyNodeRef;
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeInterest};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset, PointName};

/// Exclusive measurement points owned by `ruff_tree`.
pub(crate) enum TreePoint {
    /// Allocate worker-local scratch.
    Storage,
    /// Report immutable provider capabilities.
    Capabilities,
    /// Compute behavioral provider identity digest.
    Identity,
    /// Parse module via `ruff_python_parser::parse_unchecked`.
    Parse,
    /// Lazily materialize file comments on demand.
    Comments,
    /// Lazily build unified `ruff_python_semantic::SemanticModel` tables for the file.
    Semantic,
}

impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            TreePoint::Capabilities => {
                concat!(module_path!(), stringify!(.), stringify!(capabilities)).into()
            }
            TreePoint::Identity => {
                concat!(module_path!(), stringify!(.), stringify!(identity)).into()
            }
            TreePoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            TreePoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            TreePoint::Semantic => {
                concat!(module_path!(), stringify!(.), stringify!(semantic)).into()
            }
        }
    }
}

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(crate) struct AnnotationIdx(pub(crate) usize);

/// Which parsed AST owns a `PyNode`: the main file module or a parsed PEP 484 string annotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum AnnotationOrigin {
    /// Node belongs to the main parsed Python module.
    Main,
    /// Node belongs to parsed stringized annotation `AnnotationIdx`.
    SubAst(AnnotationIdx),
}

/// Sentinel [`PackedOrigin`] representing [`AnnotationOrigin::Main`].
pub(crate) const PACKED_ORIGIN_MAIN: PackedOrigin = PackedOrigin(u32::MAX);

/// Compact 4-byte representation of [`AnnotationOrigin`] (`u32::MAX` = `Main`, `0..u32::MAX` = `SubAst`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(crate) struct PackedOrigin(pub(crate) u32);

impl Ord for PackedOrigin {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.wrapping_add(1).cmp(&other.0.wrapping_add(1))
    }
}

impl PartialOrd for PackedOrigin {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl From<AnnotationOrigin> for PackedOrigin {
    #[inline]
    fn from(origin: AnnotationOrigin) -> Self {
        match origin {
            AnnotationOrigin::Main => PACKED_ORIGIN_MAIN,
            AnnotationOrigin::SubAst(idx) => match u32::try_from(idx.0) {
                Ok(raw) if raw < u32::MAX => Self(raw),
                Ok(_) | Err(_) => Self(u32::MAX - 1),
            },
        }
    }
}

impl From<PackedOrigin> for AnnotationOrigin {
    #[inline]
    fn from(packed: PackedOrigin) -> Self {
        if packed.0 == u32::MAX {
            Self::Main
        } else {
            match usize::try_from(packed.0) {
                Ok(idx) => Self::SubAst(AnnotationIdx(idx)),
                Err(_) => Self::SubAst(AnnotationIdx(0)),
            }
        }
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
#[repr(transparent)]
pub(crate) struct DecodedAnnotationText(pub(crate) Box<str>);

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
    pub(crate) leaf: Flag,
}

impl<'ast> From<KnownEmit<'ast>> for PyNode<'ast> {
    #[inline]
    fn from(emit: KnownEmit<'ast>) -> Self {
        Self {
            ast: emit.ast,
            parent: ParentNode::Node(emit.parent_ast),
            kind: emit.kind,
            field: emit.field,
            field_code: FieldCode::from(emit.field),
            strings: emit.child_strings,
            origin: emit.origin,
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
#[repr(transparent)]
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
#[repr(transparent)]
pub(crate) struct QualifiedText(pub(crate) CompactString);

/// Borrowed Python identifier slice passed to scope lookup helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(crate) struct IdentSlice<'a>(pub(crate) &'a str);

/// Lexical scope ordinal inside a single file's scope arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(crate) struct ScopeIdx(pub(crate) u32);

/// Symbol ordinal inside a single file's symbol arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(crate) struct SymbolIdx(pub(crate) u32);

/// Lexical nesting depth (`0` for module root).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(crate) struct ScopeDepth(pub(crate) u32);

/// Count of binding reads or writes recorded for one symbol or definition site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(crate) struct AccessCount(pub(crate) u32);

/// CSR offset entry into per-kind sorted token spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(crate) struct CsrOffset(pub(crate) u32);

/// Reusable worker-local UTF-8 byte buffer for `BindingTarget` rendering.
#[derive(Debug)]
#[repr(transparent)]
pub(crate) struct RenderBuf(pub(crate) Vec<u8>);

/// Reusable worker-local UTF-8 text buffer for scratch-formatted local facts.
#[derive(Debug)]
#[repr(transparent)]
pub(crate) struct TextScratch(pub(crate) String);

/// Index into an output token or slice buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(crate) struct SlicePos(pub(crate) usize);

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
pub(crate) struct PyTokenKindMasks {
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
    pub(crate) start: Offset,
    /// Exclusive UTF-8 end byte offset.
    pub(crate) end: Offset,
    /// Pre-mapped vocabulary `KindBits`.
    pub(crate) kind: KindBits,
    /// Whether this token is lexical trivia (`Comment` or `NonLogicalNewline`).
    pub(crate) is_trivia: Flag,
}

/// Reusable zero-alloc scratch buffers for `push_node_tokens` on one parsed Python file.
#[derive(Debug)]
pub(crate) struct TokenScratch {
    /// Sorted non-empty child byte spans.
    pub(crate) child_spans: Vec<ByteSpan>,
    /// Reusable buffer for merging multi-kind spans queried from the canonical CSR index.
    pub(crate) merged_spans: Vec<MaskedTokenSpan>,
    /// CSR offsets `[kind]..[kind+1]` into `csr_spans` for kinds `0..256` (empty until built).
    pub(crate) csr_offsets: Vec<CsrOffset>,
    /// Single-pass per-kind sorted token spans indexed by `csr_offsets`.
    pub(crate) csr_spans: Vec<MaskedTokenSpan>,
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

/// Failure while extracting a node-local Python language fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FactMiss {
    /// Property is valid for Python generally but does not apply to this node.
    Inapplicable,
    /// Numeric value exceeds the query integer domain.
    Overflow,
}

/// Borrowed UTF-8 byte slice returned by local or semantic fact queries without closures.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FactBytesSlice<'a> {
    /// Node does not carry a text value for this property.
    Absent,
    /// Borrowed UTF-8 bytes of the fact value.
    Found(ByteSlice<'a>),
}

/// Dense per-kind interest table for zero-overhead preorder pruning in `RuffPreorderWalkService`.
#[derive(Clone, Copy)]
pub(crate) struct PyInterestTable(pub(crate) [NodeInterest; 256]);

/// Fast classification of a Python `Stmt` into its `KindBits` and leaf-ness (without `operator_tag`).
#[derive(Clone, Copy)]
pub(crate) enum StmtKindInfo {
    /// Statement has `OperatorTag::Absent` with precomputed `KindBits` and leaf flag.
    NoTag(KindBits, Flag),
    /// Statement carries an operator tag (`Stmt::AugAssign`) and needs general dispatch.
    WithTag,
}
