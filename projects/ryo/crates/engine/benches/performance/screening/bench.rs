//! engine's screening workload.

use instrumentation::{Instruments, Off};
use ryo_engine::{
    Availability, ClausesService, ExactService, Numbering, Offered, Price, PriceService,
    RelationOffer, ScreenEnv, ScreenLanguage, ScreenParts, ScreenService, WitnessProgram,
    WitnessRunService,
};
use ryo_language::{IdentifierTest, LanguageNumber, NameText, SourceWords, WordForm};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RunService,
    StopsService,
};
use ryo_plan::LowerService;
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_programs::bind::service::{BindEnv, BindService};
use ryo_programs::{LinkedLanguage, RelationSupply, Supply};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    catalog::types::{Expansions, Relation},
    description::types::{KindVocabulary, LanguageName},
};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_tree::tree_read::types::Presence;
use std::marker::PhantomData;

/// Production [`LowerEnv`] with zero-cost instrumentation.
pub(crate) struct BenchLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
}
impl LowerEnv for BenchLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<Off>,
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
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<Off>,
    >;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for BenchLowerEnv {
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

/// Keep planning outside the measurement while recording literal preparation on the selected worker.
pub(crate) struct BenchBindEnv<O, D>(PhantomData<(O, D)>);
impl<O: Words<Instruments = Off>, D: Words> BindEnv for BenchBindEnv<O, D> {
    type Lower = LowerService<BenchLowerEnv>;
    type Prepare = PrepareService<KernelsService<CompareService<Off>, Off, D>, Off, D>;
    type Catalog = CatalogService;
    type Dictionaries = O;
    type Instruments = Off;
}

/// Builds the production [`LowerService`].
pub(crate) fn build_lower() -> LowerService<BenchLowerEnv> {
    ryo_plan::factory::new(LowerParts {
        sessions: BenchLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: Off,
        },
        expand: {
            let arguments = ArgumentsService::new(Off);
            let parsers = ParsersService::new(arguments.clone(), Off);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), Off);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, Off);
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                arguments,
                calls,
                Off,
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower()
}

/// Bind without measuring the planner. Literal interning belongs to the caller’s dictionary worker.
pub(crate) fn build_binder<O, D>(words: O, literals: D) -> BindService<BenchBindEnv<O, D>>
where
    O: Words<Instruments = Off>,
    D: Words,
{
    let prepare = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            literals.clone(),
            Off,
        ),
        literals,
        Off,
    );
    BindService::new(build_lower(), prepare, CatalogService, words, Off)
}

/// Builds the production [`RunService`].
pub(crate) fn build_run_service<O>(
    words: O,
) -> RunService<KernelsService<CompareService<Off>, Off, O>, StopsService<Off>, Off>
where
    O: Words<Instruments = Off>,
{
    RunService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            words,
            Off,
        ),
        StopsService::new(ryo_operators::FunctionItems::all(), Off),
        Off,
    )
}

/// Builds a linked language supplying `function` and `token-link`.
pub(crate) fn bench_linked_language() -> LinkedLanguage {
    let vocab = KindVocabulary {
        language: LanguageName::from("corpus".to_owned()),
        kinds: Vec::new(),
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let sup = |rel| RelationSupply {
        relation: rel,
        supply: Supply::Filled,
    };
    LinkedLanguage {
        vocabulary: vocab,
        supplies: vec![sup(Relation::Function), sup(Relation::TokenLink)],
        declares: Vec::new(),
    }
}

/// Builds one [`RelationOffer`] entry for the corpus language.
const fn offer(relation: Relation, numbered: Numbering) -> RelationOffer {
    let offered = Offered {
        numbered,
        expands: Expansions::Excluded,
        available: Availability::Available,
        absent: Presence::Absent,
    };
    RelationOffer { relation, offered }
}

/// Relation offers advertised by the corpus language for screening.
const SCREEN_OFFERS: [RelationOffer; 2] = [
    offer(Relation::Function, Numbering::Numbered),
    offer(Relation::TokenLink, Numbering::Unnumbered),
];

/// Identifier classifier accepting every non-empty word for word-clause screening.
struct AllIdentifiers;
impl IdentifierTest for AllIdentifiers {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (text, slot) in texts.iter().zip(out.iter_mut()) {
            *slot = if <&str>::from(*text).is_empty() {
                WordForm::NotIdentifier
            } else {
                WordForm::Identifier
            };
        }
    }
}

/// Static identifier classifier reference for `SourceWords::Declared`.
static ALL_IDENTIFIERS: AllIdentifiers = AllIdentifiers;

/// Thin `Price` forwarding wrapper exercising `Price::arrange` directly in replays.
pub(crate) struct BenchPrice<I>(PriceService<I>);
impl<I> Price for BenchPrice<I>
where
    I: Instruments,
{
    fn arrange(&self, program: &mut WitnessProgram) {
        self.0.arrange(program);
    }
}

/// Production [`ScreenEnv`] wired over measuring adapter `I`.
pub(crate) struct BenchScreenEnv<I, D>(PhantomData<(I, D)>);
impl<I, D: Words<Instruments = I>> ScreenEnv for BenchScreenEnv<I, D>
where
    I: Instruments,
{
    type Dictionaries = D;
    type Price = BenchPrice<I>;
    type Clauses = ClausesService<I>;
    type WitnessRun = WitnessRunService<I>;
    type Compare = CompareService<Off>;
    type Exact = ExactService<CatalogService, OperatorCatalogService<Off>, I>;
    type Description = DescriptionService;
    type Instruments = I;
}

/// Select the catalog-backed policy for every screening workload.
pub(crate) fn build_exact_service<I>(
    kit: I,
) -> ExactService<CatalogService, OperatorCatalogService<Off>, I>
where
    I: Instruments,
{
    ExactService::new(
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        kit,
    )
}

/// Builds the production [`ScreenService`] over measuring adapter `kit`.
pub(crate) fn build_screen_service<I, D>(
    dictionaries: D,
    kit: I,
    exact: <BenchScreenEnv<I, D> as ScreenEnv>::Exact,
) -> ScreenService<BenchScreenEnv<I, D>>
where
    D: Words<Instruments = I>,
    I: Instruments,
{
    let (price, clauses, witness) = (
        BenchPrice(PriceService::new(kit.clone())),
        ClausesService::new(kit.clone()),
        WitnessRunService::new(kit.clone()),
    );
    ScreenService::new(ScreenParts {
        dictionaries,
        price,
        clauses,
        witness_run: witness,
        compare: CompareService::new(ryo_operators::FunctionItems::all(), Off),
        exact,
        description: DescriptionService,
        instruments: kit,
    })
}

/// Returns the static kind and field name arrays for `bench_screen_language`.
pub(crate) fn screen_vocab() -> ([NameText<'static>; 3], [NameText<'static>; 1]) {
    (
        [
            NameText::from("root"),
            NameText::from("expr"),
            NameText::from("ident"),
        ],
        [NameText::from("")],
    )
}

/// Builds a [`ScreenLanguage`] describing the corpus language for `ScreenService`.
pub(crate) fn bench_screen_language<'a>(
    kinds: &'a [NameText<'static>],
    fields: &'a [NameText<'static>],
) -> ScreenLanguage<'a> {
    let words = SourceWords::Declared {
        identifier: |texts, out| ALL_IDENTIFIERS.classify(texts, out),
        columns: &[],
    };
    ScreenLanguage {
        language: LanguageNumber::from(0),
        kinds,
        fields,
        words,
        relations: &SCREEN_OFFERS,
    }
}
