//! Candidate-scoped catalog values and policy inputs.
use crate::MeasurementCount;
use crate::{ByteSpan, Integer, NameText, SuppressionKind, SyntaxProperty};
use crate::{Count, Flag};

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
    /// Textual or structural key.
    Text(String),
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

/// A missing value is distinct from an unanswered request.
#[derive(Debug)]
pub enum FactValue {
    /// The provider must answer before releasing the syntax tree.
    Pending,
    /// Includes absence when the property is undefined on the capture.
    Ready(SyntaxValue),
}

/// One file-relative property on a surviving binding.
#[derive(Debug)]
pub struct FactRequest {
    /// Original captured bytes.
    pub span: ByteSpan,
    /// Requested column.
    pub property: SyntaxProperty,
    /// Answer from this parse only.
    pub value: FactValue,
}

/// Whether to include contextual diagnostics with the requested facts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticDemand {
    /// Answer requested facts alone.
    #[default]
    FactsOnly,
    /// Also report contextual errors.
    Include,
}

/// Contextual analysis performed on the live syntax.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum FileAnalysis {
    /// Syntax and literal reads only.
    #[default]
    Syntax,
    /// Binding and scope analysis.
    Semantic,
    /// Semantic analysis including the control-flow graph.
    ControlFlow,
}

/// File-local answers returned before the parser releases its storage.
#[derive(Debug, Default)]
pub struct FileFacts {
    /// Actual passes executed, including diagnostic-only requests.
    pub analysis: FileAnalysis,
    /// Whether to collect contextual syntax diagnostics.
    pub diagnose: DiagnosticDemand,
    /// Graph storage stays empty until a path predicate survives.
    pub flow: FileFlow,
    /// Source intervals diagnosed by the parser or requested contextual pass.
    pub diagnostics: Vec<ByteSpan>,
    /// Scopes attached to syntax.
    pub annotations: Vec<ScopedAnnotation>,
    /// Original comments when requested.
    pub comments: Vec<RawComment>,
    /// Context-sensitive reads.
    pub requests: Vec<FactRequest>,
}

/// Indexed by native basic block and syntax preorder respectively.
#[derive(Debug, Default)]
pub struct FileFlow {
    /// Basic blocks in dense index order.
    pub blocks: Vec<FlowBlock>,
    /// Members in evaluation traversal order.
    pub sites: Vec<FlowSite>,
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

/// A node's position and structural context within a graph.
#[derive(Debug, Clone, Copy)]
pub struct FlowSite {
    /// Operator spelling on this production.
    pub operator: &'static str,
    /// File-relative source coordinates.
    pub span: ByteSpan,
    /// Grammar kind of the node.
    pub kind: &'static str,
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

impl From<BindingAccess> for NameText<'static> {
    fn from(value: BindingAccess) -> Self {
        match value {
            BindingAccess::Read => "read".into(),
            BindingAccess::Write => "write".into(),
            BindingAccess::ReadWrite => "read-write".into(),
            BindingAccess::Type => "type".into(),
            BindingAccess::Declaration => "declaration".into(),
        }
    }
}

impl From<BindingState> for NameText<'static> {
    fn from(value: BindingState) -> Self {
        match value {
            BindingState::Builtin => "builtin".into(),
            BindingState::Unbound => "unbound".into(),
            BindingState::UniqueDeclaration => "unique-declaration".into(),
            BindingState::AlternativeDeclarations => "alternative-declarations".into(),
        }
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
#[derive(Clone, Copy, Debug, Default)]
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
