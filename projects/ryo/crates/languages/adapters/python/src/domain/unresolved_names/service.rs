//! The `unresolved_names` service: free functions named by verb over the domain's types, with no IO and no ports. A name a row holds is made
//! from the tokens of the file, in the file's names; what cannot be resolved statically is the unknown value of its reason.

use super::interface::UnresolvedNames;
use super::types::Unresolved;
use ryo_language::{Symbol, Terms as _, TermsService, UnknownReason, unknown_reason_from_le_bytes};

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
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct UnresolvedNamesService;

impl UnresolvedNames for UnresolvedNamesService {
    type Origins<'i, I: ryo_language::Instruments + 'i> = super::types::OriginSymbols<'i, I>;
    fn origins<'i, I>(&self, instruments: &'i I) -> Self::Origins<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::OriginSymbols { instruments }
    }

    fn unknown(&self, reason: Unresolved) -> Symbol {
        TermsService.unknown_symbol(reason_code(reason))
    }
}

impl<I: ryo_language::Instruments> super::interface::UnresolvedOrigins
    for super::types::OriginSymbols<'_, I>
{
    fn unknown_path(&self) -> Symbol {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OriginSymbols.unknown_path)
            )),
            || UnresolvedNamesService.unknown(Unresolved::QualifiedOrigin),
        )
    }
}
