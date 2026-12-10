//! Composes `query validate`'s [`ValidateUseCase`] directly from `ryo_validate`, `ryo_ryoql`,
//! `ryo_plan`, and `ryo_language` with no sibling-command imports.

use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_language::{LanguagePortService, Languages};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::LowerService;
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::syntax::service::SyntaxEnv;
use ryo_ryoql::{CheckService, SyntaxService};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidatePorts, ValidateUseCaseImpl};

/// Static [`SyntaxEnv`] binding the CLI's injected measuring kit `I`.
#[derive(Debug)]
struct ValidateSyntax<I>(PhantomData<fn() -> I>);

impl<I: Instruments> SyntaxEnv for ValidateSyntax<I> {
    type Instruments = I;
}

/// Static [`CheckEnv`] binding syntax, relation catalog, operator catalog, and kit `I`.
#[derive(Debug)]
struct ValidateCheck<I>(PhantomData<fn() -> I>);

impl<I: Instruments> CheckEnv for ValidateCheck<I> {
    type Syntax = SyntaxService<ValidateSyntax<I>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Instruments = I;
}

/// Static [`LowerEnv`] binding plan lowering collaborators and kit `I`.
#[derive(Debug)]
struct ValidateLower<I>(PhantomData<fn() -> I>);

impl<I: Instruments> LowerEnv for ValidateLower<I> {
    type Compare = CompareService<I>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<I>;
    type Passes = PassesService<I>;
    type Partition = PartitionService<I>;
    type Instruments = I;
}

/// Builds a standalone `ValidateUseCase` over `languages` and `kit`.
#[must_use = "invoke validate() on the returned ValidateUseCase"]
pub(crate) fn build<I>(languages: Languages, kit: I) -> impl ValidateUseCase
where
    I: Instruments,
{
    let syntax = SyntaxService::<ValidateSyntax<I>>::new(kit.clone());
    let operators = OperatorCatalogService::new(kit.clone());
    let check = CheckService::<ValidateCheck<I>>::new(
        syntax,
        CatalogService,
        operators.clone(),
        kit.clone(),
    );
    let lower = LowerService::<ValidateLower<I>>::new(LowerParts {
        compare: CompareService::new(kit.clone()),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators,
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit.clone(),
    });
    let language = LanguagePortService::new(languages, kit.clone());
    ValidateUseCaseImpl::<ValidatePorts<_, _, _, I>>::new(
        ryo_validate::outbound::check::factory::ryoql(check, kit.clone()),
        ryo_validate::outbound::judge::factory::plan(lower, kit.clone()),
        language,
        kit,
    )
}
