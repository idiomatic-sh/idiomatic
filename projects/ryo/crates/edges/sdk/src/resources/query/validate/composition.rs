//! Once-at-construction composition of [`Validator`] and catalog spelling lookup for
//! `query::operator_word`.

use super::super::types::LanguageRegistrations;
use super::interface::ValidateEntryServicePort;
use super::types::Validator;
use crate::domain::wiring::types::SharedSyntax;
use core::marker::PhantomData;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::{LanguagePortService, Languages};
use ryo_operators::{
    CompareService, OperatorCatalog as _, OperatorCatalogService, OperatorName, OperatorWord,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::description::service::DescriptionReader;
use ryo_relations::terms::service::VocabularyReader;
use ryo_relations::{CatalogService, DescriptionService};
use ryo_ryoql::{CheckEnv, CheckService, RyoQlSyntaxEnv, RyoQlSyntaxService};
use ryo_validate::factory::ValidationFactory as _;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use std::sync::Arc;

/// Static [`RyoQlSyntaxEnv`] binding the SDK's injected measuring kit `I`.
#[derive(Debug)]
pub(super) struct ValidateSyntax<I>(PhantomData<fn() -> I>);

impl<I: Instruments> RyoQlSyntaxEnv for ValidateSyntax<I> {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = I;
}

/// Static [`CheckEnv`] binding syntax, relation catalog, operator catalog, and kit `I`.
#[derive(Debug)]
struct ValidateCheck<I>(PhantomData<fn() -> I>);

impl<I: Instruments> CheckEnv for ValidateCheck<I> {
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
    type Syntax = SharedSyntax<RyoQlSyntaxService<ValidateSyntax<I>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}

/// Bind the validation command's document reader to its recorder.
pub(super) fn build_syntax<I>(kit: I) -> RyoQlSyntaxService<ValidateSyntax<I>>
where
    I: Instruments,
{
    RyoQlSyntaxService::<ValidateSyntax<I>>::new(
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
        kit,
    )
}

/// Collaborators selected before the SDK entry is built.
pub(crate) struct QueryValidateParts<V, I> {
    /// The selected validation workflow.
    pub(crate) workflow: V,
    /// SDK measurements for each request.
    pub(crate) instruments: I,
}

/// Bind an already composed workflow to the SDK entry.
pub(crate) fn compose<V, I, T>(parts: QueryValidateParts<V, I>, bind: impl FnOnce(V, I) -> T) -> T
where
    V: ValidateUseCase,
    I: Instruments,
    T: ValidateEntryServicePort,
{
    bind(parts.workflow, parts.instruments)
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
        build_silent_validator(languages)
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
        build_validator(languages)
    }
}

/// Builds a [`Validator`] wired once with silent instrumentation (`InstrumentsOff`).
#[must_use = "invoke validate() on the returned Validator"]
fn build_silent_validator(
    languages: LanguageRegistrations<
        InstrumentsOff,
        impl ryo_language::Dictionaries<Instruments = InstrumentsOff>,
        impl ryo_tree::trees::interface::TreesServicePort,
    >,
) -> Validator<impl ValidateEntryServicePort> {
    build_validator(languages)
}

/// Builds a [`Validator`] wired once from `languages` and its own kit.
#[must_use = "invoke validate() on the returned Validator"]
fn build_validator<I>(
    languages: LanguageRegistrations<
        I,
        impl ryo_language::Dictionaries<Instruments = I>,
        impl ryo_tree::trees::interface::TreesServicePort,
    >,
) -> Validator<impl ValidateEntryServicePort>
where
    I: Instruments,
{
    let kit = languages.kit;
    let syntax = SharedSyntax(Arc::new(build_syntax(kit.clone())));
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit.clone());
    let check = CheckService::<ValidateCheck<I>>::new(
        syntax,
        CatalogService,
        operators.clone(),
        ryo_ryoql::ConditionSitesService::new(kit.clone()),
        ryo_ryoql::ObservationInputsService::new(kit.clone()),
        ryo_ryoql::ValidationService::new(CatalogService, operators.clone(), kit.clone()),
        kit.clone(),
    );
    let lower = ryo_plan::factory::new(LowerParts {
        sessions: SdkLowerEnv {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: kit.clone(),
        },
        expand: {
            let arguments = ryo_plan::ArgumentsService::new(kit.clone());
            let parsers = ryo_plan::ParsersService::new(arguments.clone(), kit.clone());
            let text =
                ryo_plan::TextOpsService::new(arguments.clone(), parsers.clone(), kit.clone());
            let calls =
                ryo_plan::OperatorsService::new(arguments.clone(), parsers, text, kit.clone());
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
        typing: ryo_plan::factory::new((
            CatalogReader::new(CatalogService, kit.clone()),
            DescriptionReader::new(DescriptionService, kit.clone()),
            VocabularyReader::new(kit.clone()),
            ryo_plan::factory::QuerySessions(kit.clone()),
        ))
        .typing(),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    })
    .lower();
    let workflow = ryo_validate::factory::new((
        ryo_validate::factory::new((check, kit.clone())).check(),
        ryo_validate::factory::new((lower, kit.clone())).judge(),
        ryo_validate::factory::new((
            LanguagePortService::new(Languages(languages.connections), kit.clone()),
            kit.clone(),
        ))
        .languages(),
        kit.clone(),
    ))
    .validate();
    Validator {
        inner: compose(
            QueryValidateParts {
                workflow,
                instruments: kit,
            },
            super::factory::new,
        ),
    }
}

/// Returns the canonical RyoQL catalog spelling for `name`.
#[must_use = "inspect or format the returned catalog spelling"]
pub(in crate::resources::query) fn build_operator_word(
    name: OperatorName,
) -> OperatorWord<'static> {
    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), InstrumentsOff).word(name)
}

/// Static [`LowerEnv`] binding plan lowering collaborators and kit `K`.
#[derive(Debug)]
struct SdkLowerEnv<K> {
    /// Source of relation descriptions.
    pub(crate) catalog: CatalogService,
    /// Operators available for logical merging.
    pub(crate) operators: OperatorCatalogService<K>,
    /// Recorder for merge and normalization.
    pub(crate) instruments: K,
}

impl<K: Instruments> LowerEnv for SdkLowerEnv<K> {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<K>,
        ryo_plan::ArgumentsService<K>,
        ryo_plan::OperatorsService<
            ryo_plan::ArgumentsService<K>,
            ryo_plan::ParsersService<ryo_plan::ArgumentsService<K>, K>,
            ryo_plan::TextOpsService<
                ryo_plan::ArgumentsService<K>,
                ryo_plan::ParsersService<ryo_plan::ArgumentsService<K>, K>,
                K,
            >,
            K,
        >,
        K,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<K>, K>;
    type Typing = ryo_plan::TypingService<
        CatalogReader<CatalogService, K>,
        DescriptionReader<DescriptionService, K>,
        VocabularyReader<K>,
        ryo_plan::factory::QuerySessions<K>,
    >;
    type Passes = PassesService<K>;
    type Partition = PartitionService<K>;
    type Instruments = K;
}

impl<K: Instruments> ryo_plan::lower::interface::MergeSessionsServicePort for SdkLowerEnv<K> {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}
