//! Encode unresolved Python names through the selected dictionary terms.

use super::interface::UnresolvedNames;
use super::types::Unresolved;
use ryo_language::{Symbol, Terms, UnknownReason, unknown_reason_from_le_bytes};

/// Numeric unknown-reason code for `reason` in the language's reserved 16..=31 range.
const fn reason_code(reason: Unresolved) -> UnknownReason {
    let raw: u8 = match reason {
        Unresolved::WildcardImport => 16_u8,
        Unresolved::DynamicDecorator => 17_u8,
        Unresolved::DynamicBase => 18_u8,
        Unresolved::StarBase => 19_u8,
        Unresolved::DynamicCallee => 20_u8,
        Unresolved::InterpolatedString => 21_u8,
        Unresolved::UnnamedRequirement => 22_u8,
        Unresolved::QualifiedOrigin => 23_u8,
    };
    unknown_reason_from_le_bytes(raw.to_le_bytes())
}

/// The `unresolved_names` concept's implementation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct UnresolvedNamesService<T, I> {
    /// Reserved terms in language dictionaries.
    terms: T,
    /// Provider's recorder.
    instruments: I,
}
impl<T: Terms, I: ryo_language::Instruments> UnresolvedNamesService<T, I> {
    /// Select the dictionary terms and the recording kit.
    #[must_use = "returns the bound unknown symbol policy"]
    pub(crate) const fn new(terms: T, instruments: I) -> Self {
        Self { terms, instruments }
    }
}
impl<T: Terms, I: ryo_language::Instruments> UnresolvedNames for UnresolvedNamesService<T, I> {
    fn unknown(&self, reason: Unresolved) -> Symbol {
        self.terms.unknown_symbol(reason_code(reason))
    }
}

impl<T: Terms, I: ryo_language::Instruments> super::interface::UnresolvedOrigins
    for UnresolvedNamesService<T, I>
{
    fn unknown_path(&self) -> Symbol {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OriginSymbols.unknown_path)
            )),
            || self.unknown(Unresolved::QualifiedOrigin),
        )
    }
}
