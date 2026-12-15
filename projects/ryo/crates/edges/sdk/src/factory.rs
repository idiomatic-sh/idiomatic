//! Bind a caller-selected validation workflow to the SDK.

use crate::query::{InstrumentsOff, LanguageRegistrations, Validator};
use crate::resources::query::validate::composition;
use crate::resources::query::validate::interface::ValidateEntryServicePort;
use instrumentation::Instruments;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;

/// Build a reusable validation entry. Each request passes the SDK schema before
/// the supplied recorder measures dispatch to the selected workflow.
///
/// Implement [`ValidateUseCase`] from `idiomatic-sh-ryo-validate` and [`Instruments`]
/// from `idiomatic-instrumentation` using versions compatible with the SDK.
/// Import [`crate::query::ValidateEntryServicePort`] to call `validate`.
#[must_use = "call validate on the returned entry"]
pub fn new(
    workflow: impl ValidateUseCase,
    instruments: impl Instruments,
) -> impl ValidateEntryServicePort {
    composition::build(workflow, instruments)
}

impl Validator<()> {
    /// Builds and wires a validator once over `languages` with silent instrumentation.
    ///
    /// Functions borrowing this handle can accept `&Validator<impl ValidateEntryServicePort>`
    /// with both names imported from `ryo::query`.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn new(
        languages: LanguageRegistrations<
            InstrumentsOff,
            impl ryo_language::Dictionaries<Instruments = InstrumentsOff>,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
    ) -> Validator<impl ValidateEntryServicePort> {
        Self::instrumented(languages)
    }

    /// Builds and wires a validator once over `languages` while recording instrumentation points
    /// on the registration bundle's kit.
    #[must_use = "invoke validate() on the constructed Validator"]
    pub fn instrumented<I>(
        languages: LanguageRegistrations<
            I,
            impl ryo_language::Dictionaries<Instruments = I>,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
    ) -> Validator<impl ValidateEntryServicePort>
    where
        I: Instruments,
    {
        let parts = composition::build_registered(languages);
        Validator {
            inner: new(parts.workflow, parts.instruments),
        }
    }
}
