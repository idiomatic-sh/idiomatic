//! Contract for decoded token properties and canonical binary64 formatting and exactness.

use super::types::{DecodedText, FloatBits, FloatBuffer};
use crate::author::concepts::element_reads::types::Elements;
use ryo_relations::cells::types::Flag;
use ryo_relations::description::types::PropertyId;
use ryo_relations::table::types::{NameText, Position};

/// Reads parser-decoded token values and scalar properties, and spells/checks binary64 values.
pub trait DecodedServicePort {
    /// Formats `bits` into canonical decimal spelling inside `buffer` without heap allocation.
    fn binary64_text<'b>(&self, bits: FloatBits, buffer: &'b mut FloatBuffer) -> NameText<'b>;

    /// Reads the primary decoded text recorded for the element at `at`.
    fn decoded_at<'e>(&self, elements: &'e Elements, at: Position) -> DecodedText<'e>;

    /// Reports whether `bits` preserves every significant digit written in `written`.
    /// Providers strip separators, leading zeros and decimal exponents. A zero may
    /// therefore have only its radix prefix, its decimal point or no remaining bytes.
    fn exact_digits(&self, written: NameText<'_>, bits: FloatBits) -> Flag;

    /// Reads scalar parser `property` recorded for the element at `at`.
    fn property_at<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
        property: PropertyId,
    ) -> DecodedText<'e>;
}
