//! Structural vocabulary, syntax property, capability, and control-flow operator data types.

/// Native representation of child ordinals across the four-byte range.
type ChildOrdinalStorage = u32;
/// Packed grammar word storing kind, field, and scalar property codes.
type GrammarWord = u16;
/// Production position in the language kind table.
type GrammarIndex = u16;

/// Field word in the description contract.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FieldWord(String);

/// Owned word or string literal text stored in compiled structural and comparison plans.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WordText(pub(super) Box<str>);

impl AsRef<str> for WordText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<Box<str>> for WordText {
    fn from(value: Box<str>) -> Self {
        Self(value)
    }
}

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
pub struct LanguageName(pub(super) String);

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

/// Zero-based position of an element among its parent's children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChildOrdinal(pub ChildOrdinalStorage);

impl From<u32> for ChildOrdinal {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<ChildOrdinal> for u32 {
    fn from(value: ChildOrdinal) -> Self {
        value.0
    }
}

/// Grammar code naming the field an element fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FieldCode(pub GrammarWord);

impl From<u16> for FieldCode {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<FieldCode> for u16 {
    fn from(value: FieldCode) -> Self {
        value.0
    }
}

/// Numeric grammar kind of a node or token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KindBits(pub GrammarWord);

impl From<u16> for KindBits {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<KindBits> for u16 {
    fn from(value: KindBits) -> Self {
        value.0
    }
}

/// Parser vocabulary code for a scalar node property.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PropertyId(pub GrammarWord);

impl From<u16> for PropertyId {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<PropertyId> for u16 {
    fn from(value: PropertyId) -> Self {
        value.0
    }
}

/// Parser verdict for a parsed file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SyntaxAcceptance {
    /// The parser accepted the input.
    Accepted,
    /// The parser refused the input.
    Rejected,
    /// The parser supplied no verdict.
    Undetermined,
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

/// Whether a language provider supports a given [`SyntaxProperty`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PropertySupport {
    /// The provider implements this syntax property.
    Supported,
    /// The provider does not implement this syntax property.
    Unsupported,
}

/// 64-bit capability mask over the closed 41-variant [`SyntaxProperty`] catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SyntaxPropertyMask(pub(super) u64);

/// Whether a provider's [`SyntaxProperty::StaticName`] implies verbatim raw source bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RawNameNormalization {
    /// Conservative setting: `StaticName` may be normalized from character entities or other
    /// alternate raw spellings, so raw-byte needle inference is forbidden.
    Normalized,
    /// Provider guarantees that case-invariant ASCII `StaticName` spellings appear literally in
    /// raw source bytes unless backslash-escaped or non-ASCII.
    VerbatimOrBackslashEscaped,
}

/// Whether a provider's [`SyntaxProperty::StringDecoded`] is recoverable from the node's own raw span.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StringDecodedSource {
    /// Decoded string content is derived strictly from the matched node's own raw source bytes
    /// (allowing backslash/entity escape alternatives when screening).
    LocalSpan,
    /// Decoded string content may resolve across semantic aliases (for example, `const k = "!"; f(k)`),
    /// so raw-byte needle screening on the node's own span is unsound and must not be inferred.
    AliasResolved,
}

/// Grammar multiplicity classification of a named child field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FieldMultiplicity {
    /// Field holds at most one direct child production (e.g., `lhs`, `rhs`, `callee`).
    Single,
    /// Field may hold multiple direct child productions (e.g., `keys`, `values`, `arguments`).
    Multiple,
}

/// Single 64-bit word inside a [`MultiValuedFields`] bitset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct FieldMaskWord(pub(super) u64);

/// Fixed 512-bit bitmask of grammar [`FieldCode`]s that may hold multiple direct children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MultiValuedFields {
    /// Eight 64-bit words covering field codes `0..512`.
    pub(super) words: [FieldMaskWord; 8],
}

/// Sound escape introducer classes for `SyntaxProperty::StringDecoded` pre-parse screening.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EscapeIntroducers {
    /// Decoded strings cannot introduce alternate spellings via escape bytes.
    None,
    /// Only `\u` escapes can encode arbitrary printable ASCII bytes outside `"/\`,
    /// and no escape sequence joins substrings across line breaks.
    UnicodeEscapeOnly,
    /// Only `\x`, `\u`, `\U` can encode arbitrary printable ASCII bytes outside `'"/\ `,
    /// and `\` followed by `\n` or `\r` may join split substrings across line breaks.
    HexUnicodeOrLineJoin,
    /// Backslash (`\`) may introduce arbitrary escape sequences inside string literals.
    Backslash,
    /// Backslash (`\`) or ampersand (`&`) may introduce escape sequences or character references.
    BackslashAndAmpersand,
    /// Doubled quote delimiters may encode literal quote characters inside string literals.
    DoubledQuote,
}

/// Whether emitted `SyntaxProperty::BindingTarget` values always appear verbatim in raw source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BindingTargetSource {
    /// Every emitted `BindingTarget` spelling appears verbatim in raw source bytes.
    Verbatim,
    /// Emitted `BindingTarget` values may include synthetic placeholders not present verbatim in source.
    MayBeSynthetic,
}

/// Whether a provider exposes scoped syntax attribute directives via `scoped_directives`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DirectiveSupport {
    /// Provider does not expose scoped syntax directives.
    Unsupported,
    /// Provider exposes scoped attribute directives through `scoped_directives`.
    ScopedAttributes,
}

/// Whether a provider supports `O(matching_bindings)` indexed binding-root lookup via `binding_nodes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BindingRootSupport {
    /// Provider does not expose indexed binding-node roots.
    Unsupported,
    /// Provider exposes `binding_nodes` and a supported file semantic summary.
    Supported,
}

/// Immutable provider capability contract validated at logical and physical compile time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProviderCapabilities {
    /// Closed bitmask of `SyntaxProperty` variants supported on AST nodes.
    pub supported_properties: SyntaxPropertyMask,
    /// Closed bitmask of `SyntaxProperty` variants supported on lexical tokens.
    pub token_properties: SyntaxPropertyMask,
    /// Raw-byte normalization guarantee for `SyntaxProperty::StaticName` and `QualifiedName`.
    pub static_name_raw_bytes: RawNameNormalization,
    /// Locality guarantee for `SyntaxProperty::StringDecoded` raw-byte screening.
    pub string_decoded_source: StringDecodedSource,
    /// Fields that may yield multiple direct child productions (`FieldChild::Multiple`).
    pub multi_valued_fields: MultiValuedFields,
    /// Sound escape introducer bytes for `SyntaxProperty::StringDecoded` pre-parse screening.
    pub escape_introducers: EscapeIntroducers,
    /// Whether every emitted `SyntaxProperty::BindingTarget` appears verbatim in raw source.
    pub binding_target_source: BindingTargetSource,
    /// Whether the provider exposes scoped attribute directives via `scoped_directives`.
    pub scoped_directives: DirectiveSupport,
    /// Whether the provider exposes indexed `binding_nodes` and a supported semantic summary.
    pub binding_root_axis: BindingRootSupport,
}
