//! Structural vocabulary, syntax property, capability, and control-flow operator data types.

mod capabilities;
mod flow;
mod syntax;

pub use self::capabilities::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    FieldMultiplicity, MultiValuedFields, PropertySupport, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxPropertyMask,
};
pub use self::flow::{FlowOperator, UnknownFlowOperator};
pub use self::syntax::{ChildOrdinal, FieldCode, KindBits, PropertyId, SyntaxAcceptance};

/// Field word in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FieldWord(String);

impl From<String> for FieldWord {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<FieldWord> for String {
    fn from(value: FieldWord) -> Self {
        value.0
    }
}

impl AsRef<str> for FieldWord {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Fixed name in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FixedName(String);

impl From<String> for FixedName {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<FixedName> for String {
    fn from(value: FixedName) -> Self {
        value.0
    }
}

impl AsRef<str> for FixedName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Production position in the language kind table.
type GrammarIndex = u16;

/// Grammar bounds in vocabulary order. Both sets include lexical kinds.
/// A production without a declaration permits every kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrammarClosure {
    /// Root production index.
    pub root: GrammarIndex,
    /// Possible immediate children.
    pub children: Vec<GrammarIndex>,
    /// Possible proper descendants, including immediate children.
    pub descendants: Vec<GrammarIndex>,
}

/// Kind vocabulary in the description contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindVocabulary {
    /// Static production bounds supplied by the grammar.
    pub grammar: Vec<GrammarClosure>,
    /// Grammar productions that span an entire file.
    pub roots: Vec<KindWord>,
    /// Language that owns these spellings.
    pub language: LanguageName,
    /// Node kinds recognized by this language.
    pub kinds: Vec<KindWord>,
    /// Field names recognized by the language.
    pub fields: Vec<FieldWord>,
    /// Names with a fixed vocabulary entry.
    pub fixed: Vec<FixedName>,
}

/// Kind word in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KindWord(String);

impl From<String> for KindWord {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<KindWord> for String {
    fn from(value: KindWord) -> Self {
        value.0
    }
}

impl AsRef<str> for KindWord {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Language name in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LanguageName(String);

impl From<String> for LanguageName {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<LanguageName> for String {
    fn from(value: LanguageName) -> Self {
        value.0
    }
}

impl AsRef<str> for LanguageName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// One catalog property requested on an already bound source range.
#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, strum::EnumCount, strum::EnumIter,
)]
pub enum SyntaxProperty {
    /// Shape independent of source positions.
    ExpressionKey,
    /// Whether evaluation is free of side effects.
    ExpressionPure,
    /// Integer base.
    NumericRadix,
    /// Exact integer magnitude.
    NumericValue,
    /// Original digits, including separators.
    NumericDigits,
    /// Type suffix.
    NumericSuffix,
    /// Floating-point form.
    NumericFloat,
    /// Inclusive lower bound of an integer or range.
    RangeStart,
    /// Sortable key for a signed numeric constant.
    NumericOrder,
    /// Inclusive upper bound of an integer or range.
    RangeEnd,
    /// Static spelling of a name or constant key.
    StaticName,
    /// Import-resolved dotted or path-qualified symbol name (e.g. `asyncio.timeout`, `std::mem::drop`).
    QualifiedName,
    /// Whether the value preserves the significant digits of the source literal.
    NumericExact,
    /// Decoded string content.
    StringDecoded,
    /// Raw literal form.
    StringRaw,
    /// Escapes in the literal.
    StringEscaped,
    /// Name of an annotation.
    DecorationTarget,
    /// Source arguments of an annotation.
    DecorationArguments,
    /// Individual decoration keys, with their original source ranges.
    DecorationItem,
    /// Declaration start of the resolved symbol.
    BindingId,
    /// Declaration category.
    BindingKind,
    /// Resolution state of a reference.
    BindingState,
    /// Read or write access at this occurrence.
    BindingAccess,
    /// Number of reads of this symbol.
    BindingReads,
    /// Number of writes to this symbol.
    BindingWrites,
    /// Lexical scope identity.
    ScopeId,
    /// Whether control can reach the block.
    FlowReachable,
    /// Whether the block exits implicitly.
    FlowImplicitReturn,
    /// Parse outcome of a pattern literal.
    PatternStatus,
    /// Flags of a pattern literal.
    PatternFlags,
    /// Character leaves of a pattern with source ranges.
    PatternCharacter,
    /// Character classes of a pattern with source ranges.
    PatternClass,
    /// Number of stable initializer steps to a target.
    BindingDepth,
    /// Number of reads in value position.
    BindingValueReads,
    /// File locations of the declarations of a symbol.
    BindingDeclaration,
    /// Path query scoped to a control flow region.
    FlowPath,
    /// Adjacent character sequences in a bracket expression.
    PatternSequence,
    /// Parser diagnostic ranges for a pattern or its flags.
    PatternIssue,
    /// Backreferences and their relation to the capture.
    PatternReference,
    /// Stable target of an unreassigned declaration.
    BindingTarget,
    /// Canonical runtime-value equality key for a pure compile-time constant expression.
    ConstantKey,
}

impl SyntaxProperty {
    /// Closed catalog of all 41 syntax properties in canonical `SyntaxPropertyMask::bit` order (`0..41`).
    pub const ALL: [Self; 41_usize] = [
        Self::ExpressionKey,
        Self::ExpressionPure,
        Self::NumericRadix,
        Self::NumericValue,
        Self::NumericDigits,
        Self::NumericSuffix,
        Self::NumericFloat,
        Self::RangeStart,
        Self::NumericOrder,
        Self::RangeEnd,
        Self::StaticName,
        Self::QualifiedName,
        Self::NumericExact,
        Self::StringDecoded,
        Self::StringRaw,
        Self::StringEscaped,
        Self::DecorationTarget,
        Self::DecorationArguments,
        Self::DecorationItem,
        Self::BindingId,
        Self::BindingKind,
        Self::BindingState,
        Self::BindingAccess,
        Self::BindingReads,
        Self::BindingWrites,
        Self::ScopeId,
        Self::FlowReachable,
        Self::FlowImplicitReturn,
        Self::PatternStatus,
        Self::PatternFlags,
        Self::PatternCharacter,
        Self::PatternClass,
        Self::BindingDepth,
        Self::BindingValueReads,
        Self::BindingDeclaration,
        Self::FlowPath,
        Self::PatternSequence,
        Self::PatternIssue,
        Self::PatternReference,
        Self::BindingTarget,
        Self::ConstantKey,
    ];
}
