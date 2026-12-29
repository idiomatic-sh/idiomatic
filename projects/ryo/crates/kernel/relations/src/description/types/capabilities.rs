//! Compile-time provider capability and field-multiplicity contracts.

use super::{FieldCode, SyntaxProperty};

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
pub struct SyntaxPropertyMask(u64);

impl SyntaxPropertyMask {
    /// Empty mask supporting zero syntax properties.
    pub const EMPTY: Self = Self(0);
    /// Full mask supporting all 41 catalog syntax properties.
    pub const ALL: Self = Self((1_u64 << 41_u32) - 1_u64);

    /// Map one [`SyntaxProperty`] variant to its unique bit position without integer casts.
    #[must_use]
    pub const fn bit(property: SyntaxProperty) -> u64 {
        match property {
            SyntaxProperty::ExpressionKey => 1_u64 << 0_u32,
            SyntaxProperty::ExpressionPure => 1_u64 << 1_u32,
            SyntaxProperty::NumericRadix => 1_u64 << 2_u32,
            SyntaxProperty::NumericValue => 1_u64 << 3_u32,
            SyntaxProperty::NumericDigits => 1_u64 << 4_u32,
            SyntaxProperty::NumericSuffix => 1_u64 << 5_u32,
            SyntaxProperty::NumericFloat => 1_u64 << 6_u32,
            SyntaxProperty::RangeStart => 1_u64 << 7_u32,
            SyntaxProperty::NumericOrder => 1_u64 << 8_u32,
            SyntaxProperty::RangeEnd => 1_u64 << 9_u32,
            SyntaxProperty::StaticName => 1_u64 << 10_u32,
            SyntaxProperty::QualifiedName => 1_u64 << 11_u32,
            SyntaxProperty::NumericExact => 1_u64 << 12_u32,
            SyntaxProperty::StringDecoded => 1_u64 << 13_u32,
            SyntaxProperty::StringRaw => 1_u64 << 14_u32,
            SyntaxProperty::StringEscaped => 1_u64 << 15_u32,
            SyntaxProperty::DecorationTarget => 1_u64 << 16_u32,
            SyntaxProperty::DecorationArguments => 1_u64 << 17_u32,
            SyntaxProperty::DecorationItem => 1_u64 << 18_u32,
            SyntaxProperty::BindingId => 1_u64 << 19_u32,
            SyntaxProperty::BindingKind => 1_u64 << 20_u32,
            SyntaxProperty::BindingState => 1_u64 << 21_u32,
            SyntaxProperty::BindingAccess => 1_u64 << 22_u32,
            SyntaxProperty::BindingReads => 1_u64 << 23_u32,
            SyntaxProperty::BindingWrites => 1_u64 << 24_u32,
            SyntaxProperty::ScopeId => 1_u64 << 25_u32,
            SyntaxProperty::FlowReachable => 1_u64 << 26_u32,
            SyntaxProperty::FlowImplicitReturn => 1_u64 << 27_u32,
            SyntaxProperty::PatternStatus => 1_u64 << 28_u32,
            SyntaxProperty::PatternFlags => 1_u64 << 29_u32,
            SyntaxProperty::PatternCharacter => 1_u64 << 30_u32,
            SyntaxProperty::PatternClass => 1_u64 << 31_u32,
            SyntaxProperty::BindingDepth => 1_u64 << 32_u32,
            SyntaxProperty::BindingValueReads => 1_u64 << 33_u32,
            SyntaxProperty::BindingDeclaration => 1_u64 << 34_u32,
            SyntaxProperty::FlowPath => 1_u64 << 35_u32,
            SyntaxProperty::PatternSequence => 1_u64 << 36_u32,
            SyntaxProperty::PatternIssue => 1_u64 << 37_u32,
            SyntaxProperty::PatternReference => 1_u64 << 38_u32,
            SyntaxProperty::BindingTarget => 1_u64 << 39_u32,
            SyntaxProperty::ConstantKey => 1_u64 << 40_u32,
        }
    }

    /// Return a mask with `property` added.
    #[must_use]
    pub const fn with(self, property: SyntaxProperty) -> Self {
        Self(self.0 | Self::bit(property))
    }

    /// Return a mask with `property` removed.
    #[must_use]
    pub const fn without(self, property: SyntaxProperty) -> Self {
        Self(self.0 & !Self::bit(property))
    }

    /// Check whether `property` is supported by this mask.
    #[must_use]
    pub const fn support(self, property: SyntaxProperty) -> PropertySupport {
        if (self.0 & Self::bit(property)) != 0 {
            PropertySupport::Supported
        } else {
            PropertySupport::Unsupported
        }
    }
}

impl FromIterator<SyntaxProperty> for SyntaxPropertyMask {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = SyntaxProperty>,
    {
        let mut mask = Self::EMPTY;
        for prop in iter {
            mask = mask.with(prop);
        }
        mask
    }
}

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

/// Fixed 512-bit bitmask of grammar [`FieldCode`]s that may hold multiple direct children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MultiValuedFields {
    /// Eight 64-bit words covering field codes `0..512`.
    words: [u64; 8],
}

impl MultiValuedFields {
    /// Exclusive upper bound on field codes representable in this bitmask.
    pub const CAPACITY: usize = 512_usize;

    /// Empty mask (all fields treated as singleton).
    pub const EMPTY: Self = Self { words: [0_u64; 8] };

    /// Return a mask with `field` marked multi-valued.
    ///
    /// # Panics
    /// Panics if `u16::from(field)` is at or above [`Self::CAPACITY`].
    #[must_use]
    pub fn with(mut self, field: FieldCode) -> Self {
        self.insert(field);
        self
    }

    /// Checked insertion marking `field` as multi-valued.
    ///
    /// # Errors
    /// Returns `Err(field)` if `u16::from(field)` is at or above [`Self::CAPACITY`].
    pub fn try_insert(&mut self, field: FieldCode) -> Result<(), FieldCode> {
        let idx = usize::from(u16::from(field));
        if let Some(word) = self.words.get_mut(idx >> 6_u32) {
            *word |= 1_u64 << (idx & 63_usize);
            Ok(())
        } else {
            Err(field)
        }
    }

    /// Mark `field` as multi-valued in this mask.
    ///
    /// # Panics
    /// Panics if `u16::from(field)` is at or above [`Self::CAPACITY`].
    pub fn insert(&mut self, field: FieldCode) {
        let idx = usize::from(u16::from(field));
        assert!(
            idx < Self::CAPACITY,
            "MultiValuedFields capacity ({}) exceeded by field code {idx}",
            Self::CAPACITY
        );
        if let Some(word) = self.words.get_mut(idx >> 6_u32) {
            *word |= 1_u64 << (idx & 63_usize);
        }
    }

    /// Classify the multiplicity of `field`.
    ///
    /// Field codes at or above [`Self::CAPACITY`] conservatively report [`FieldMultiplicity::Multiple`]
    /// so an unrepresentable code is never silently assumed singleton.
    #[must_use]
    pub fn multiplicity(self, field: FieldCode) -> FieldMultiplicity {
        let idx = usize::from(u16::from(field));
        match self.words.get(idx >> 6_u32) {
            Some(word) if (*word & (1_u64 << (idx & 63_usize))) != 0_u64 => {
                FieldMultiplicity::Multiple
            }
            Some(_) => FieldMultiplicity::Single,
            None => FieldMultiplicity::Multiple,
        }
    }
}

impl FromIterator<FieldCode> for MultiValuedFields {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = FieldCode>,
    {
        let mut mask = Self::EMPTY;
        for field in iter {
            mask.insert(field);
        }
        mask
    }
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
