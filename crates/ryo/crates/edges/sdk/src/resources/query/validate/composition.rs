//! Per-call composition of `query::validate` and catalog spelling lookup for `query::operator_word`.

use crate::domain::language::types::LanguageRegistrations;
use crate::domain::wiring::types::{SdkCheckEnv, SdkLowerEnv, SdkSyntaxEnv};
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::{LanguageConnection, LanguagePort, LanguagePortService, Languages};
use ryo_operators::{
    CompareService, OperatorCatalog as _, OperatorCatalogService, OperatorName, OperatorWord,
};
use ryo_plan::LowerService;
use ryo_plan::lower::service::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::{CheckService, SyntaxService};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::{CheckPort, JudgePort};

/// Supplied collaborator parts wired by [`compose`].
pub(crate) struct QueryValidateParts<C, J, L, K> {
    /// Front RyoQL checker port.
    pub(crate) check: C,
    /// Plan lowering and typing judge port.
    pub(crate) judge: J,
    /// Linked languages port.
    pub(crate) language: L,
    /// Measuring kit.
    pub(crate) kit: K,
}

/// Wires a validator from its supplied check, judge, language, and measurement parts; it only
/// constructs.
pub(crate) fn compose<C, J, L, K, V, F>(parts: QueryValidateParts<C, J, L, K>, make: F) -> V
where
    C: CheckPort,
    J: JudgePort,
    L: LanguagePort,
    K: Instruments,
    F: FnOnce(C, J, L, K) -> V,
{
    make(parts.check, parts.judge, parts.language, parts.kit)
}

/// Concrete `ValidateUseCase` wired over the SDK's static check, judge, and language services.
pub(crate) fn build_validator<K>(linked: Vec<LanguageConnection>, kit: K) -> impl ValidateUseCase
where
    K: Instruments,
{
    let syntax = SyntaxService::<SdkSyntaxEnv<K>>::new(kit.clone());
    let operators = OperatorCatalogService::new(kit.clone());
    let check =
        CheckService::<SdkCheckEnv<K>>::new(syntax, CatalogService, operators.clone(), kit.clone());
    let lower = LowerService::<SdkLowerEnv<K>>::new(LowerParts {
        compare: CompareService::new(kit.clone()),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators,
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    });
    let language = LanguagePortService::new(Languages(linked), kit.clone());
    let parts = QueryValidateParts {
        check: ryo_validate::outbound::check::factory::ryoql(check, kit.clone()),
        judge: ryo_validate::outbound::judge::factory::plan(lower, kit.clone()),
        language,
        kit,
    };
    compose(
        parts,
        ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::<
            ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<_, _, _, K>,
        >::new,
    )
}

/// Builds a validator for `languages` using [`InstrumentsOff`].
#[must_use = "invoke validate() on the returned ValidateUseCase"]
pub(super) fn build_for_registrations(
    languages: &LanguageRegistrations<InstrumentsOff>,
) -> impl ValidateUseCase {
    build_validator(languages.registered().to_vec(), InstrumentsOff)
}

/// Returns the canonical RyoQL catalog spelling for `name`.
#[must_use = "inspect or format the returned catalog spelling"]
pub(super) fn build_operator_word(name: OperatorName) -> OperatorWord<'static> {
    OperatorCatalogService::new(InstrumentsOff).word(name)
}
