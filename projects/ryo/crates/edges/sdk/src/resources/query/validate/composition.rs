//! Once-at-construction composition of [`Validator`] and catalog spelling lookup for
//! `query::operator_word`.

use super::types::{MeasuredValidation, Validator};
use crate::domain::language::types::LanguageRegistrations;
use crate::domain::wiring::types::{SdkSyntaxEnv, SharedSyntax};
use core::marker::PhantomData;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::{LanguagePortService, Languages};
use ryo_operators::{
    CompareService, OperatorCatalog as _, OperatorCatalogService, OperatorName, OperatorWord,
};
use ryo_plan::LowerService;
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::description::service::DescriptionReader;
use ryo_relations::terms::service::VocabularyReader;
use ryo_relations::{CatalogService, DescriptionService};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::{CheckService, DocumentSyntaxService};
use ryo_validate::domain::validation_languages::interface::ValidationLanguages;
use ryo_validate::inbound::use_cases::validate::service::ValidationLanguagesService;
use ryo_validate::{CheckPort, JudgePort};
use std::sync::Arc;

/// Checker dependencies selected for this entry.
#[derive(Debug)]
struct SdkCheckEnv<K>(PhantomData<K>);

impl<K: Instruments> CheckEnv for SdkCheckEnv<K> {
    type Syntax = SharedSyntax<DocumentSyntaxService<SdkSyntaxEnv<K>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<K>;
    type Instruments = K;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Plan lowering dependencies selected for this entry.
#[derive(Debug)]
struct SdkLowerEnv<K>(PhantomData<K>);

impl<K: Instruments> LowerEnv for SdkLowerEnv<K> {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<K>;
    type Expand = ryo_plan::ExpansionService<
        Self::Catalog,
        Self::Operators,
        ArgumentsService<K>,
        OperatorsService<
            ArgumentsService<K>,
            ParsersService<ArgumentsService<K>, K>,
            TextOpsService<ArgumentsService<K>, ParsersService<ArgumentsService<K>, K>, K>,
            K,
        >,
        K,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<K>, K>;
    type Typing = ryo_plan::TypingService<
        CatalogReader<CatalogService, K>,
        DescriptionReader<DescriptionService, K>,
        VocabularyReader<K>,
        K,
    >;
    type Passes = PassesService<K>;
    type Partition = PartitionService<K>;
    type Instruments = K;
}

/// Supplied collaborator parts wired by [`compose`].
pub(crate) struct QueryValidateParts<C, J, L, K> {
    /// Front RyoQL checker port.
    pub(crate) check: C,
    /// Plan lowering and typing judge port.
    pub(crate) judge: J,
    /// Linked language resolver.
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
    L: ValidationLanguages<Instruments = K>,
    K: Instruments,
    F: FnOnce(C, J, L, K) -> V,
{
    make(parts.check, parts.judge, parts.language, parts.kit)
}

/// Builds a [`Validator`] wired once with silent instrumentation (`InstrumentsOff`).
#[must_use = "invoke validate() on the returned Validator"]
pub(super) fn build_silent_validator(
    languages: LanguageRegistrations<InstrumentsOff>,
) -> Validator {
    build_validator(languages)
}

/// Builds a [`Validator`] wired once from `languages` and its own kit.
#[must_use = "invoke validate() on the returned Validator"]
pub(super) fn build_validator<I>(languages: LanguageRegistrations<I>) -> Validator
where
    I: Instruments,
{
    let kit = languages.kit;
    let syntax = SharedSyntax(Arc::new(DocumentSyntaxService::<SdkSyntaxEnv<I>>::new(
        ryo_ryoql::ProgramTextService::new(
            ryo_ryoql::ProgramLineService::new(
                ryo_ryoql::QuerySyntaxService::new(
                    ryo_ryoql::QueryTokensService::new(kit.clone()),
                    kit.clone(),
                ),
                ryo_ryoql::QueryTokensService::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::ProgramIdentityService::new(kit.clone()),
            kit.clone(),
        ),
        kit.clone(),
    )));
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit.clone());
    let check = CheckService::<SdkCheckEnv<I>>::new(
        syntax,
        CatalogService,
        operators.clone(),
        ryo_ryoql::ConditionSitesService::new(kit.clone()),
        ryo_ryoql::ObservationInputsService::new(kit.clone()),
        ryo_ryoql::ValidationService::new(CatalogService, operators.clone(), kit.clone()),
        kit.clone(),
    );
    let lower = LowerService::<SdkLowerEnv<I>>::new(LowerParts {
        catalog: CatalogService,
        operators: operators.clone(),
        expand: {
            let arguments = ArgumentsService::new(kit.clone());
            let parsers = ParsersService::new(arguments.clone(), kit.clone());
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
            let calls = OperatorsService::new(arguments.clone(), parsers, text, kit.clone());
            ryo_plan::ExpansionService::new(
                CatalogService,
                operators.clone(),
                arguments,
                calls,
                kit.clone(),
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), kit.clone()),
            kit.clone(),
        ),
        typing: ryo_plan::TypingService::new(
            CatalogReader::new(CatalogService, kit.clone()),
            DescriptionReader::new(DescriptionService, kit.clone()),
            VocabularyReader::new(kit.clone()),
            kit.clone(),
        ),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    });
    let parts = QueryValidateParts {
        check: ryo_validate::outbound::check::factory::ryoql(check, kit.clone()),
        judge: ryo_validate::outbound::judge::factory::plan(lower, kit.clone()),
        language: ValidationLanguagesService::new(
            LanguagePortService::new(Languages(languages.connections), kit.clone()),
            kit.clone(),
        ),
        kit: kit.clone(),
    };
    let inner = compose(
        parts,
        ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::<
            ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts<_, _, _, I>,
        >::new,
    );
    Validator {
        inner: Box::new(MeasuredValidation {
            inner,
            instruments: kit,
        }),
    }
}

/// Returns the canonical RyoQL catalog spelling for `name`.
#[must_use = "inspect or format the returned catalog spelling"]
pub(super) fn build_operator_word(name: OperatorName) -> OperatorWord<'static> {
    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InstrumentsOff).word(name)
}
