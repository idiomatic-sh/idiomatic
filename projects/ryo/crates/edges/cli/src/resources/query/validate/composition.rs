//! Composes `query validate`'s [`ValidateCommand`] directly from `ryo_validate`, `ryo_ryoql`,
//! `ryo_plan`, `ryo_operators`, and `ryo_language` with no sibling-command imports.

use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_language::LanguagePortService;
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::description::service::DescriptionReader;
use ryo_relations::terms::service::VocabularyReader;
use ryo_relations::{CatalogService, DescriptionService};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::ryo_ql_syntax::service::RyoQlSyntaxEnv;
use ryo_ryoql::{CheckService, RyoQlSyntaxService};
use ryo_validate::factory::ValidationFactory as _;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;

use super::command::ValidateCommand;

/// Static [`RyoQlSyntaxEnv`] binding the CLI's injected measuring kit `I`.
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
    type Syntax = RyoQlSyntaxService<ValidateSyntax<I>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}

/// Static [`LowerEnv`] binding plan lowering collaborators and kit `I`.
#[derive(Debug)]
struct ValidateLower<I> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<I>,
    /// Recorder for merge and normalization.
    instruments: I,
}

impl<I: Instruments> LowerEnv for ValidateLower<I> {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<I>,
        ArgumentsService<I>,
        OperatorsService<
            ArgumentsService<I>,
            ParsersService<ArgumentsService<I>, I>,
            TextOpsService<ArgumentsService<I>, ParsersService<ArgumentsService<I>, I>, I>,
            I,
        >,
        I,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<I>, I>;
    type Typing = ryo_plan::TypingService<
        CatalogReader<CatalogService, I>,
        DescriptionReader<DescriptionService, I>,
        VocabularyReader<I>,
        ryo_plan::factory::QuerySessions<I>,
    >;
    type Passes = PassesService<I>;
    type Partition = PartitionService<I>;
    type Instruments = I;
}

impl<I: Instruments> ryo_plan::lower::interface::MergeSessionsServicePort for ValidateLower<I> {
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

/// Builds a composed [`ValidateCommand`] over the edge's registered languages, render, and kit.
#[must_use = "invoke run() or answer() on the returned ValidateCommand"]
pub(crate) fn build<I, R, Words, Trees>(
    edge: &crate::edge::Edge<I, R, Words, Trees>,
) -> ValidateCommand<'_, impl ValidateUseCase, OperatorCatalogService<I>, I, R>
where
    R: crate::output::render::interface::Render,
    I: Instruments,
{
    let kit = edge.kit.clone();
    let syntax = build_syntax(kit.clone());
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
        sessions: ValidateLower {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: kit.clone(),
        },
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
    let language = LanguagePortService::new(edge.registered.languages.clone(), kit.clone());
    let validator = ryo_validate::factory::new((
        ryo_validate::factory::new((check, kit.clone())).check(),
        ryo_validate::factory::new((lower, kit.clone())).judge(),
        ryo_validate::factory::new((language, kit.clone())).languages(),
        kit,
    ))
    .validate();
    ValidateCommand::new(validator, operators, edge.kit.clone(), &edge.render)
}
