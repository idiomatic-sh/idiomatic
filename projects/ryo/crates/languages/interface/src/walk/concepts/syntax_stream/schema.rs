//! Candidate-scoped catalog values and policy inputs.
use crate::MeasurementCount;
use crate::{ByteSpan, Integer, KindBits, NameText, SuppressionKind};
use crate::{Count, Flag};
use compact_str::CompactString;
pub use ryo_relations::description::types::{FlowOperator, UnknownFlowOperator};
use std::rc::Rc;

/// Byte ranges of a grammar annotation and the production it governs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopedAnnotation {
    /// Original annotation, including its delimiters.
    pub span: ByteSpan,
    /// Complete extent of the annotated production.
    pub owner: ByteSpan,
}

/// An optional catalog property with a closed value domain.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyntaxValue {
    /// No such property on this syntax.
    Absent,
    /// Integer or truth value.
    Number(Integer),
    /// Textual or structural key (inline up to 24 UTF-8 bytes with zero heap allocation).
    Text(CompactString),
    /// Parse outcome of a pattern.
    PatternStatus(PatternStatus),
    /// Resolution of a lexical name.
    BindingState(BindingState),
    /// Reference or declaration role.
    BindingAccess(BindingAccess),
    /// Token structure and numeric constraints, aligned in preorder.
    Expression(ExpressionKey),
    /// Floating order in the declared or default precision and the contextual binary32 order.
    FloatOrder {
        /// Ordinary sort key.
        key: String,
        /// Rounding constraints to apply when comparing operands.
        precision: FloatPrecision,
    },
    /// One value and relative source range for each member of a collection.
    Items(Box<[SyntaxItem]>),
}

/// Precision of a floating literal, including the alternate order for a
/// literal whose type is determined by its peer.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum FloatPrecision {
    /// A binary32 literal.
    Single,
    /// A binary64 literal.
    Double,
    /// The alternate ordering key when the peer requires binary32.
    Inferred(String),
}

/// A policy observes a range without permission to replace it.
#[derive(Clone, Copy, Debug)]
pub struct SuppressionRequest<'a> {
    /// Policy name.
    pub kind: SuppressionKind,
    /// Selected names.
    pub argument: NameText<'a>,
    /// Original result range.
    pub span: ByteSpan,
}

/// Candidate decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// Publish this candidate.
    Publish,
    /// Suppress this candidate.
    Suppress,
}

/// One element of a candidate-local collection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyntaxItem {
    /// Relative to the original capture.
    pub span: ByteSpan,
    /// Canonical element key.
    pub key: SyntaxItemKey,
}

/// Collection members keep their semantic domain until guard evaluation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyntaxItemKey {
    /// A source-derived name or spelling.
    Text(Box<str>),
    /// Pattern diagnostic category.
    PatternIssue(PatternStatus),
    /// Position of a backreference.
    PatternReference(PatternReference),
    /// Unicode sequence in a class.
    PatternSequence(PatternSequence),
    /// Structure of a character class.
    PatternClass(PatternClass),
    /// Character spelling and Unicode code point, including isolated surrogates.
    PatternCharacter {
        /// Notation in the source.
        escape: CharacterEscape,
        /// Unicode code point.
        code_point: u32,
    },
}

/// Source notation of a pattern character.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CharacterEscape {
    /// Unescaped text.
    Literal,
    /// Named control character.
    Control,
    /// Hexadecimal byte.
    Hex,
    /// Unicode escape.
    Unicode,
    /// Octal escape with its digit count, including leading zeros.
    Octal(usize),
    /// Other escaped character.
    Escaped,
}

impl From<CharacterEscape> for NameText<'static> {
    fn from(value: CharacterEscape) -> Self {
        match value {
            CharacterEscape::Literal => "literal".into(),
            CharacterEscape::Control => "control".into(),
            CharacterEscape::Hex => "hex".into(),
            CharacterEscape::Unicode => "unicode".into(),
            CharacterEscape::Octal(_) => "octal".into(),
            CharacterEscape::Escaped => "escaped".into(),
        }
    }
}

/// Structural spelling with one entry for each contextual numeric literal.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ExpressionKey {
    /// Token boundaries and integer magnitudes.
    pub shape: Box<str>,
    /// Numeric constraints in source order.
    pub literals: Box<[LiteralKey]>,
}

/// Literal types that may be inferred from a comparison peer.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum LiteralKey {
    /// An empty suffix can unify with any explicit integer suffix.
    Integer(Box<str>),
    /// Explicit single precision, widened after rounding.
    Single(u64),
    /// Explicit double precision.
    Double(u64),
    /// Double and single precision, rounded independently.
    Inferred(u64, u64),
}

/// Context-sensitive equivalence of two expressions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Compatibility {
    /// Both expressions agree at the shared precision.
    Compatible,
    /// Shape or type constraints conflict.
    Distinct,
}

impl From<(&ExpressionKey, &ExpressionKey)> for Compatibility {
    /// Compare with contextual type inference. Compatibility is not transitive.
    fn from((this, other): (&ExpressionKey, &ExpressionKey)) -> Self {
        let agrees = this.shape == other.shape
            && this.literals.len() == other.literals.len()
            && this
                .literals
                .iter()
                .zip(&other.literals)
                .all(|(left, right)| match (left, right) {
                    (LiteralKey::Integer(lhs), LiteralKey::Integer(rhs)) => {
                        lhs.is_empty() || rhs.is_empty() || lhs == rhs
                    }
                    (LiteralKey::Inferred(_, lhs), LiteralKey::Single(rhs))
                    | (LiteralKey::Single(rhs), LiteralKey::Inferred(_, lhs))
                    | (
                        LiteralKey::Inferred(lhs, _),
                        LiteralKey::Double(rhs) | LiteralKey::Inferred(rhs, _),
                    )
                    | (LiteralKey::Double(rhs), LiteralKey::Inferred(lhs, _)) => lhs == rhs,
                    _ => left == right,
                });
        if agrees {
            Self::Compatible
        } else {
            Self::Distinct
        }
    }
}

/// Parser-owned delimiters and the unmodified inner text in source coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RawComment {
    /// Whole comment.
    pub span: ByteSpan,
    /// Content without delimiters.
    pub body: ByteSpan,
}

/// Whether a surviving projection uses a comment policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommentDemand {
    /// No applicable candidates.
    Dormant,
    /// Return parsed comments in source order.
    Requested,
}

/// Indexed by native basic block and syntax preorder respectively.
#[derive(Debug)]
pub struct FileFlow {
    /// Basic blocks in dense index order.
    pub blocks: Vec<FlowBlock>,
    /// Members in evaluation traversal order.
    pub sites: Vec<FlowSite>,
}

impl FileFlow {
    /// Create an empty file control-flow graph.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            blocks: Vec::new(),
            sites: Vec::new(),
        }
    }
}

/// Control-flow region reachable from a single entry node.
#[derive(Clone, Debug)]
pub struct FlowRegion {
    /// Projected blocks and sites for the reachable region only.
    pub graph: Rc<FileFlow>,
    /// Local entry block index inside `graph.blocks`.
    pub entry: Count,
}

impl FlowRegion {
    /// Create an empty control-flow region.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            graph: Rc::new(FileFlow::empty()),
            entry: Count::ZERO,
        }
    }
}

/// Terminal effect of a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowEnd {
    /// No terminal effect.
    Open,
    /// Fall off the end of a function.
    Implicit,
    /// Explicit return without a value.
    Empty,
    /// Explicit value.
    Value,
    /// Exceptional exit.
    Throw,
}

/// Edges retain their native order.
#[derive(Clone, Debug)]
pub struct FlowBlock {
    /// Reachability as recorded by the front end.
    pub reachable: Flag,
    /// Normal and exceptional successors.
    pub edges: Vec<(FlowEdge, Count)>,
    /// Ordered syntax positions of instructions.
    pub instructions: Vec<Count>,
    /// Terminating effect.
    pub end: FlowEnd,
    /// Positions of member nodes, in traversal order.
    pub members: Vec<Count>,
}

/// Vocabulary-bound grammar kind identity recorded on a control-flow graph site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlowKind {
    /// Transparent wrapper site carrying no emitted vocabulary production kind.
    Transparent,
    /// Emitted production bound to the language's closed `KindBits` vocabulary.
    Kind(KindBits),
}

impl From<KindBits> for FlowKind {
    fn from(bits: KindBits) -> Self {
        Self::Kind(bits)
    }
}

/// A node's position and structural context within a graph.
#[derive(Debug, Clone, Copy)]
pub struct FlowSite {
    /// Operator spelling on this production.
    pub operator: FlowOperator,
    /// File-relative source coordinates.
    pub span: ByteSpan,
    /// Grammar kind of the node.
    pub kind: FlowKind,
    /// Enclosing syntax position.
    pub parent: Count,
    /// Containing block.
    pub block: Count,
    /// Index among the block's members.
    pub ordinal: Count,
}

/// Transfers within a control-flow graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FlowEdge {
    /// Execution continues after the block completes.
    Control,
    /// An exception transfers control during execution of the block.
    Exception,
}

/// Parse outcome of a pattern and its flags.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PatternStatus {
    /// The pattern parsed successfully.
    Valid,
    /// The pattern body is invalid.
    Malformed,
    /// The flags are invalid.
    MalformedFlags,
}

/// Position of a backreference relative to its capture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PatternReference {
    /// The reference occurs within the group.
    Nested,
    /// The group and reference occupy different alternatives.
    Disjunctive,
    /// The group is inside a separate negative assertion.
    Negated,
    /// The group lies behind the reference in reverse matching.
    Backward,
    /// The reference occurs before the group in forward matching.
    Forward,
    /// The group precedes the reference in matching order.
    Preceding,
}

/// Adjacent Unicode sequence in a character class.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PatternSequence {
    /// High and low UTF-16 surrogates.
    SurrogatePair,
    /// A base followed by a combining mark.
    CombiningMark,
    /// A character followed by an emoji modifier.
    EmojiModifier,
    /// Two regional indicators.
    RegionalIndicator,
    /// Characters linked by a zero-width joiner.
    JoinedCluster,
}

/// Structure of a bracketed character class.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PatternClass {
    /// No members.
    Empty,
    /// One or more members.
    Populated,
    /// The complement of the listed members.
    Negated,
}

/// Result of parsing a closed semantic enum from its canonical byte spelling.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ParsedEnum<T> {
    /// Input matched one closed variant of `T`.
    Matched(T),
    /// Input did not match any known variant spelling.
    Unknown,
}

/// Resolution of an identifier in its scope.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindingState {
    /// Provided by the language environment.
    Builtin,
    /// No declaration is visible.
    Unbound,
    /// One visible declaration.
    UniqueDeclaration,
    /// Multiple declarations of the same symbol.
    AlternativeDeclarations,
}

impl BindingState {
    /// Total number of closed `BindingState` variants.
    pub const COUNT: usize = 4_usize;

    /// Canonical lowercase kebab-case spelling of this binding state.
    #[inline]
    #[must_use = "binding state spellings identify closed enum variants"]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Unbound => "unbound",
            Self::UniqueDeclaration => "unique-declaration",
            Self::AlternativeDeclarations => "alternative-declarations",
        }
    }

    /// Dense `0..Self::COUNT` index suitable for fixed-size dispatch tables.
    #[inline]
    #[must_use = "dense indices address fixed-size BindingState dispatch tables"]
    pub const fn dense_index(self) -> usize {
        match self {
            Self::Builtin => 0_usize,
            Self::Unbound => 1_usize,
            Self::UniqueDeclaration => 2_usize,
            Self::AlternativeDeclarations => 3_usize,
        }
    }

    /// Parse a `BindingState` from its canonical UTF-8 byte spelling.
    #[inline]
    #[must_use = "inspect ParsedEnum to handle matched or unknown binding states"]
    pub fn from_bytes(bytes: &[u8]) -> ParsedEnum<Self> {
        match bytes {
            b"builtin" => ParsedEnum::Matched(Self::Builtin),
            b"unbound" => ParsedEnum::Matched(Self::Unbound),
            b"unique-declaration" => ParsedEnum::Matched(Self::UniqueDeclaration),
            b"alternative-declarations" => ParsedEnum::Matched(Self::AlternativeDeclarations),
            _ => ParsedEnum::Unknown,
        }
    }
}

/// Role of a single occurrence of a name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BindingAccess {
    /// Read a value.
    Read,
    /// Assign a value.
    Write,
    /// Read and update a value.
    ReadWrite,
    /// Refer to a type.
    Type,
    /// Introduce a binding.
    Declaration,
}

impl BindingAccess {
    /// Total number of closed `BindingAccess` variants.
    pub const COUNT: usize = 5_usize;

    /// Canonical lowercase kebab-case spelling of this binding access role.
    #[inline]
    #[must_use = "binding access spellings identify closed enum variants"]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::ReadWrite => "read-write",
            Self::Type => "type",
            Self::Declaration => "declaration",
        }
    }

    /// Dense `0..Self::COUNT` index suitable for fixed-size dispatch tables.
    #[inline]
    #[must_use = "dense indices address fixed-size BindingAccess dispatch tables"]
    pub const fn dense_index(self) -> usize {
        match self {
            Self::Read => 0_usize,
            Self::Write => 1_usize,
            Self::ReadWrite => 2_usize,
            Self::Type => 3_usize,
            Self::Declaration => 4_usize,
        }
    }

    /// Parse a `BindingAccess` from its canonical UTF-8 byte spelling.
    #[inline]
    #[must_use = "inspect ParsedEnum to handle matched or unknown binding access roles"]
    pub fn from_bytes(bytes: &[u8]) -> ParsedEnum<Self> {
        match bytes {
            b"read" => ParsedEnum::Matched(Self::Read),
            b"write" => ParsedEnum::Matched(Self::Write),
            b"read-write" => ParsedEnum::Matched(Self::ReadWrite),
            b"type" => ParsedEnum::Matched(Self::Type),
            b"declaration" => ParsedEnum::Matched(Self::Declaration),
            _ => ParsedEnum::Unknown,
        }
    }
}

impl From<BindingAccess> for NameText<'static> {
    fn from(value: BindingAccess) -> Self {
        value.as_str().into()
    }
}

impl From<BindingState> for NameText<'static> {
    fn from(value: BindingState) -> Self {
        value.as_str().into()
    }
}

impl From<PatternReference> for NameText<'static> {
    fn from(value: PatternReference) -> Self {
        match value {
            PatternReference::Nested => "nested".into(),
            PatternReference::Disjunctive => "disjunctive".into(),
            PatternReference::Negated => "negated".into(),
            PatternReference::Backward => "backward".into(),
            PatternReference::Forward => "forward".into(),
            PatternReference::Preceding => "preceding".into(),
        }
    }
}

impl From<PatternSequence> for NameText<'static> {
    fn from(value: PatternSequence) -> Self {
        match value {
            PatternSequence::SurrogatePair => "surrogate-pair".into(),
            PatternSequence::CombiningMark => "combining-mark".into(),
            PatternSequence::EmojiModifier => "emoji-modifier".into(),
            PatternSequence::RegionalIndicator => "regional-indicator".into(),
            PatternSequence::JoinedCluster => "joined-cluster".into(),
        }
    }
}

impl From<PatternClass> for NameText<'static> {
    fn from(value: PatternClass) -> Self {
        match value {
            PatternClass::Empty => "empty".into(),
            PatternClass::Populated => "populated".into(),
            PatternClass::Negated => "negated".into(),
        }
    }
}

impl From<PatternStatus> for NameText<'static> {
    fn from(value: PatternStatus) -> Self {
        match value {
            PatternStatus::Valid => "valid".into(),
            PatternStatus::Malformed => "malformed".into(),
            PatternStatus::MalformedFlags => "malformed-flags".into(),
        }
    }
}

/// Per-file observations for the Stream operation.
#[derive(Clone, Copy, Debug)]
pub struct StreamTotals {
    /// Source lexemes consumed including trivia.
    pub lexemes_scanned: u64,
    /// Lexical callbacks delivered to the visitor.
    pub tokens_delivered: u64,
    /// Subtree roots skipped at the request of the visitor.
    pub subtrees_skipped: u64,
}

/// Individual events recorded at the end of each file.
#[derive(Clone, Copy, Debug)]
pub enum StreamCount {
    /// Total lexemes scanned.
    LexemesScanned(u64),
    /// Total tokens delivered.
    TokensDelivered(u64),
    /// Total subtrees skipped.
    SubtreesSkipped(u64),
}

impl From<StreamCount> for MeasurementCount {
    fn from(event: StreamCount) -> Self {
        let (name, amount) = match event {
            StreamCount::LexemesScanned(value) => (stringify!(lexemes_scanned), value),
            StreamCount::TokensDelivered(value) => (stringify!(tokens_delivered), value),
            StreamCount::SubtreesSkipped(value) => (stringify!(subtrees_skipped), value),
        };
        Self {
            name: name.into(),
            value: amount.into(),
        }
    }
}

/// Convert a 4-bit value (`0..=15`) into a lowercase ASCII hexadecimal character.
#[inline]
fn hex_nibble(nibble: u8) -> char {
    if nibble < 10_u8 {
        char::from(b'0' + nibble)
    } else {
        char::from(b'a' + (nibble - 10_u8))
    }
}

/// Encode a signed 128-bit integer magnitude into the canonical lexicographically sortable
/// `SyntaxProperty::NumericOrder` key (`"i{0|1}{bits:032x}"`), normalizing `-0` to `+0`.
#[must_use = "numeric order keys are emitted as SyntaxProperty::NumericOrder values"]
pub fn encode_int_order(negative: Flag, magnitude: u128) -> SyntaxValue {
    let (tag, bits) = if negative == Flag::Raised && magnitude > 0_u128 {
        ('0', !magnitude)
    } else {
        ('1', magnitude)
    };
    let mut key = CompactString::with_capacity(34_usize);
    key.push('i');
    key.push(tag);
    for byte in bits.to_be_bytes() {
        key.push(hex_nibble(byte >> 4_u8));
        key.push(hex_nibble(byte & 0x0f_u8));
    }
    SyntaxValue::Text(key)
}

/// Encode a signed `i128` into the canonical lexicographically sortable
/// `SyntaxProperty::NumericOrder` key (`"i{0|1}{bits:032x}"`).
#[must_use = "numeric order keys are emitted as SyntaxProperty::NumericOrder values"]
pub fn encode_i128_order(value: i128) -> SyntaxValue {
    let negative = if value < 0_i128 {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    encode_int_order(negative, value.unsigned_abs())
}

/// Encode an IEEE-754 `f64` into the canonical lexicographically sortable
/// `SyntaxProperty::NumericOrder` key (`"f{ordered:016x}"`), normalizing `-0.0` to `+0.0`
/// and mapping `NaN` to `SyntaxValue::Absent`.
#[must_use = "numeric order keys are emitted as SyntaxProperty::NumericOrder values"]
pub fn encode_float_order(value: f64) -> SyntaxValue {
    if value.is_nan() {
        return SyntaxValue::Absent;
    }
    let raw_bits = value.to_bits();
    let bits = if raw_bits == (-0.0_f64).to_bits() {
        0_u64
    } else {
        raw_bits
    };
    let ordered = if (bits & (1_u64 << 63_u32)) != 0_u64 {
        !bits
    } else {
        bits ^ (1_u64 << 63_u32)
    };
    let mut key = CompactString::with_capacity(17_usize);
    key.push('f');
    for byte in ordered.to_be_bytes() {
        key.push(hex_nibble(byte >> 4_u8));
        key.push(hex_nibble(byte & 0x0f_u8));
    }
    SyntaxValue::Text(key)
}
