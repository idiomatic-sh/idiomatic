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
    fn unknown(&self, reason: Unresolved) -> Symbol {
        TermsService.unknown_symbol(reason_code(reason))
    }
}

/// The worker's measured projection of the unresolved names vocabulary.
#[derive(Clone)]
pub(super) struct OriginSymbolsService<I, P> {
    /// Recorder selected at worker construction.
    instruments: I,
    /// Vocabulary used for each entry.
    vocabulary: P,
}

impl<I: ryo_language::Instruments, P> OriginSymbolsService<I, P> {
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) const fn new(instruments: I, vocabulary: P) -> Self {
        Self {
            instruments,
            vocabulary,
        }
    }
}

impl<I: ryo_language::Instruments, P: UnresolvedNames> super::interface::OriginSymbolsServicePort
    for OriginSymbolsService<I, P>
{
    fn unknown_path(&self) -> Symbol {
        self.instruments.measure_leaf(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OriginSymbols.unknown_path)
            )),
            || self.vocabulary.unknown(Unresolved::QualifiedOrigin),
        )
    }
}
