//! The `unresolved_names` service: free functions named by verb over the domain's types, with no IO and no ports. A name a row holds is made
//! from the tokens of the file, in the file's names; what cannot be resolved statically is the unknown value of its reason.
use super::interface::UnresolvedNamesServicePort;
use super::types::Unresolved;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Symbol;
use ryo_language::TermsServicePort;
use ryo_language::UnknownReason;

/// Numeric unknown-reason code for `reason` in the language's reserved 16..=31 range.
impl From<Unresolved> for UnknownReason {
    fn from(reason: Unresolved) -> Self {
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
        Self::from(raw)
    }
}

/// The worker's measured projection of the unresolved names vocabulary.
#[derive(Clone)]
pub(super) struct UnresolvedNamesService<I, P> {
    /// Recorder selected at worker construction.
    instruments: I,
    /// Vocabulary used for each entry.
    vocabulary: P,
}

impl<I: Instruments, P> UnresolvedNamesService<I, P> {
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) const fn new(instruments: I, vocabulary: P) -> Self {
        Self {
            instruments,
            vocabulary,
        }
    }
}

impl<I: Instruments, P: TermsServicePort> UnresolvedNamesServicePort
    for UnresolvedNamesService<I, P>
{
    fn unknown(&self, reason: Unresolved) -> Symbol {
        self.vocabulary.unknown_symbol(UnknownReason::from(reason))
    }

    fn unknown_path(&self) -> Symbol {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OriginSymbols.unknown_path)
            )),
            || self.unknown(Unresolved::QualifiedOrigin),
        )
    }
}
