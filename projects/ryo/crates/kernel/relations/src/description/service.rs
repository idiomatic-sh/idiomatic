//! Structural capability operations and bitmask trait implementations.

use super::interface::DescriptionServicePort;
use super::types::{
    FieldCode, FieldMaskWord, FieldMultiplicity, KindBits, MultiValuedFields, PropertySupport,
    SyntaxProperty, SyntaxPropertyMask,
};
use core::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, Index, Sub, SubAssign};
use instrumentation::{Instruments, PointName};
use ryo_table::table::types::Count;

/// Single-bit representation for one [`SyntaxProperty`] within [`SyntaxPropertyMask`].
type PropertyMaskBit = u64;

/// Description capability service with injected instrumentation.
pub(super) struct DescriptionService<I> {
    /// Measurement kit injected at construction.
    instruments: I,
}

impl<I: Instruments> DescriptionService<I> {
    /// Bind the capability service to the caller's instruments.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> DescriptionServicePort for DescriptionService<I> {
    fn property_support(
        &self,
        mask: SyntaxPropertyMask,
        property: SyntaxProperty,
    ) -> PropertySupport {
        self.instruments
            .measure(PointName::from(module_path!()), || mask[property])
    }

    fn field_multiplicity(&self, fields: MultiValuedFields, field: FieldCode) -> FieldMultiplicity {
        self.instruments
            .measure(PointName::from(module_path!()), || fields[field])
    }
}

impl FieldCode {
    /// A field absent from the grammar.
    pub const NO_FIELD: Self = Self(0);
}

impl KindBits {
    /// Zero grammar kind code.
    pub const ZERO: Self = Self(0);
    /// Maximum parser vocabulary budget.
    pub const KIND_LIMIT: Count = Count(1024);
}

impl SyntaxProperty {
    /// Closed catalog of all 41 syntax properties in canonical `SyntaxPropertyMask` bit order (`0..41`).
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

/// Map one [`SyntaxProperty`] variant to its unique bit position without integer casts.
const fn property_bit(property: SyntaxProperty) -> PropertyMaskBit {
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

impl SyntaxPropertyMask {
    /// Empty mask supporting zero syntax properties.
    pub const EMPTY: Self = Self(0);
    /// Full mask supporting all 41 catalog syntax properties.
    pub const ALL: Self = Self((1_u64 << 41_u32) - 1_u64);
}

impl From<SyntaxProperty> for SyntaxPropertyMask {
    #[inline]
    fn from(property: SyntaxProperty) -> Self {
        Self(property_bit(property))
    }
}

impl BitOr<SyntaxProperty> for SyntaxPropertyMask {
    type Output = Self;

    #[inline]
    fn bitor(self, rhs: SyntaxProperty) -> Self::Output {
        Self(self.0 | property_bit(rhs))
    }
}

impl BitOr for SyntaxPropertyMask {
    type Output = Self;

    #[inline]
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign<SyntaxProperty> for SyntaxPropertyMask {
    #[inline]
    fn bitor_assign(&mut self, rhs: SyntaxProperty) {
        self.0 |= property_bit(rhs);
    }
}

impl BitOrAssign for SyntaxPropertyMask {
    #[inline]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for SyntaxPropertyMask {
    type Output = Self;

    #[inline]
    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for SyntaxPropertyMask {
    #[inline]
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

impl Sub<SyntaxProperty> for SyntaxPropertyMask {
    type Output = Self;

    #[inline]
    fn sub(self, rhs: SyntaxProperty) -> Self::Output {
        Self(self.0 & !property_bit(rhs))
    }
}

impl Sub for SyntaxPropertyMask {
    type Output = Self;

    #[inline]
    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 & !rhs.0)
    }
}

impl SubAssign<SyntaxProperty> for SyntaxPropertyMask {
    #[inline]
    fn sub_assign(&mut self, rhs: SyntaxProperty) {
        self.0 &= !property_bit(rhs);
    }
}

impl SubAssign for SyntaxPropertyMask {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.0 &= !rhs.0;
    }
}

impl Index<SyntaxProperty> for SyntaxPropertyMask {
    type Output = PropertySupport;

    #[inline]
    fn index(&self, property: SyntaxProperty) -> &Self::Output {
        if (self.0 & property_bit(property)) != 0_u64 {
            &PropertySupport::Supported
        } else {
            &PropertySupport::Unsupported
        }
    }
}

impl Extend<SyntaxProperty> for SyntaxPropertyMask {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = SyntaxProperty>,
    {
        for prop in iter {
            *self |= prop;
        }
    }
}

impl FromIterator<SyntaxProperty> for SyntaxPropertyMask {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = SyntaxProperty>,
    {
        let mut mask = Self::EMPTY;
        mask.extend(iter);
        mask
    }
}

impl MultiValuedFields {
    /// Exclusive upper bound on field codes representable in this bitmask.
    pub(super) const CAPACITY: usize = 512_usize;

    /// Empty mask (all fields treated as singleton).
    pub const EMPTY: Self = Self {
        words: [FieldMaskWord(0_u64); 8],
    };

    /// Set the bit for `field` after asserting it fits within [`Self::CAPACITY`].
    fn set_field(&mut self, field: FieldCode) {
        let idx = usize::from(u16::from(field));
        assert!(
            idx < Self::CAPACITY,
            "MultiValuedFields capacity ({}) exceeded by field code {idx}",
            Self::CAPACITY
        );
        if let Some(word) = self.words.get_mut(idx >> 6_u32) {
            word.0 |= 1_u64 << (idx & 63_usize);
        }
    }
}

impl BitOr<FieldCode> for MultiValuedFields {
    type Output = Self;

    #[inline]
    fn bitor(mut self, rhs: FieldCode) -> Self::Output {
        self.set_field(rhs);
        self
    }
}

impl BitOrAssign<FieldCode> for MultiValuedFields {
    #[inline]
    fn bitor_assign(&mut self, rhs: FieldCode) {
        self.set_field(rhs);
    }
}

impl BitOr for MultiValuedFields {
    type Output = Self;

    #[inline]
    fn bitor(mut self, rhs: Self) -> Self::Output {
        self |= rhs;
        self
    }
}

impl BitOrAssign for MultiValuedFields {
    #[inline]
    fn bitor_assign(&mut self, rhs: Self) {
        for (dst, src) in self.words.iter_mut().zip(rhs.words) {
            dst.0 |= src.0;
        }
    }
}

impl Index<FieldCode> for MultiValuedFields {
    type Output = FieldMultiplicity;

    #[inline]
    fn index(&self, field: FieldCode) -> &Self::Output {
        let idx = usize::from(u16::from(field));
        match self.words.get(idx >> 6_u32) {
            Some(word) if (word.0 & (1_u64 << (idx & 63_usize))) != 0_u64 => {
                &FieldMultiplicity::Multiple
            }
            Some(_) => &FieldMultiplicity::Single,
            None => &FieldMultiplicity::Multiple,
        }
    }
}

impl Extend<FieldCode> for MultiValuedFields {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = FieldCode>,
    {
        for field in iter {
            self.set_field(field);
        }
    }
}

impl FromIterator<FieldCode> for MultiValuedFields {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = FieldCode>,
    {
        let mut mask = Self::EMPTY;
        mask.extend(iter);
        mask
    }
}
