//! Construct the lowering dependency shared by validation replay drivers.
use instrumentation::Off;
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::{
    ArgumentsService, LowerEnv, LowerParts, LowerService, OperatorsService, ParsersService,
    PartitionService, PassesService, TextOpsService,
};
use ryo_relations::{CatalogService, DescriptionService, TermsService};

/// Zero-cost lowering environment for inner `LowerService`.
pub(crate) struct BenchLowerEnv;

impl LowerEnv for BenchLowerEnv {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Expand = ryo_plan::ExpansionService<
        Self::Catalog,
        Self::Operators,
        ArgumentsService<Off>,
        OperatorsService<
            ArgumentsService<Off>,
            ParsersService<ArgumentsService<Off>, Off>,
            TextOpsService<ArgumentsService<Off>, ParsersService<ArgumentsService<Off>, Off>, Off>,
            Off,
        >,
        Off,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = ryo_plan::TypingService<CatalogService, DescriptionService, TermsService, Off>;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

/// Build an uninstrumented production [`LowerService`].
pub(crate) fn lower_service() -> LowerService<BenchLowerEnv> {
    let operators = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    LowerService::new(LowerParts {
        catalog: CatalogService,
        operators: operators.clone(),
        expand: {
            let arguments = ArgumentsService::new(Off);
            let parsers = ParsersService::new(arguments.clone(), Off);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), Off);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, Off);
            ryo_plan::ExpansionService::new(CatalogService, operators, arguments, calls, Off)
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: ryo_plan::TypingService::new(CatalogService, DescriptionService, TermsService, Off),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
}
