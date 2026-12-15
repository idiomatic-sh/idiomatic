//! engine's screening workload.

use crate::workers::Workers;
use instrumentation::{Instruments, Off};
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::{
    Availability, ExactServicePort, Numbering, Offered, RelationOffer, ScreenLanguage, ScreenParts,
    ScreenServicePort,
};
use ryo_engine::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenFile, ScreenWord, WordMatch, WordScan,
};
use ryo_language::{ByteSlice, SourcePath};
use ryo_language::{IdentifierTest, LanguageNumber, NameText, SourceWords, WordForm};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RunService,
    StopsService,
};
use ryo_operators::{FrontierPlace, InputNumber, RuleOrdinal};
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_replay::ReplayError;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{schema::ColumnNumber, types::Count},
};

use ryo_plan::lower::types::LowerParts;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};

use ryo_programs::{LinkedLanguage, RelationSupply, Supply};
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::types::{Expansions, Relation},
    description::types::{KindVocabulary, LanguageName},
};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_tree::tree_read::types::Presence;

/// Production merge session with zero-cost instrumentation.
pub(crate) struct BenchLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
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

/// Production operator graph runner shared by the scan and cross-file replays.
pub(crate) type BenchRunner<O, Prefix> =
    RunService<KernelsService<CompareService<Off>, Off, O>, StopsService<Off, Prefix>, Off>;

/// Builds the production lowerer.
pub(crate) fn build_lower() -> impl ryo_plan::lower::interface::LowerServicePort {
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
            ryo_relations::factory::new(Off),
            ryo_plan::factory::new(Off).sessions(),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower()
}

/// Bind without measuring the planner. Literal interning belongs to the caller’s dictionary worker.
pub(crate) fn build_binder<O, D>(
    words: O,
    literals: D,
) -> impl ryo_programs::bind::interface::BindServicePort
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
    ryo_programs::factory::new(ryo_programs::selection::types::BindParts {
        lower: build_lower(),
        prepare,
        catalog: CatalogService,
        dictionaries: words,
        instruments: Off,
    })
    .binder()
}

/// Builds the production [`RunService`].
pub(crate) fn build_run_service<O, Prefix>(words: O, prefix: Prefix) -> BenchRunner<O, Prefix>
where
    Prefix: PrefixServicePort,
    O: Words<Instruments = Off>,
{
    RunService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            words,
            Off,
        ),
        StopsService::new(ryo_operators::FunctionItems::all(), prefix, Off),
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

/// Select the catalog-backed policy for every screening workload.
pub(crate) fn build_exact_service<I>(kit: I) -> impl ExactServicePort + Send + Sync
where
    I: Instruments,
{
    ryo_engine::factory::new(ryo_engine::screen::types::ExactInputs {
        catalog: CatalogService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        instruments: kit,
    })
    .exact()
}

/// Builds the production [`ScreenServicePort`] over measuring adapter `kit`.
pub(crate) fn build_screen_service<I, D>(
    dictionaries: D,
    kit: I,
    exact: impl ExactServicePort + Send + Sync,
) -> impl ScreenServicePort
where
    D: Words<Instruments = I>,
    I: Instruments,
{
    let (price, clauses, witness) = (
        ryo_engine::factory::new(ryo_engine::screen::types::CostInputs {
            compactor: ryo_engine::factory::new(kit.clone()).compact(),
            price: Count::from,
            instruments: kit.clone(),
        })
        .cost(),
        ryo_engine::factory::new(kit.clone()).clauses(),
        ryo_engine::factory::new(ryo_engine::selection::types::WitnessRunInputs {
            guards: ryo_engine::factory::new(kit.clone()).probe(),
            instruments: kit.clone(),
        })
        .witness_run(),
    );
    ryo_engine::factory::new(ScreenParts {
        dictionaries,
        price,
        clauses,
        witness_run: witness,
        compare: CompareService::new(ryo_operators::FunctionItems::all(), Off),
        exact,
        description: DescriptionService,
        instruments: kit,
    })
    .screen()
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

/// Builds a [`ScreenLanguage`] describing the corpus language for `ScreenServicePort`.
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

/// Bind both the pricing policy and screen to the measuring worker before preparation.
pub(crate) fn bind_screen<I, D, O, T, A, Prefix>(
    workers: Workers<I, D, O, T, A, Prefix>,
) -> (impl ScreenServicePort, O, T)
where
    I: Instruments,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
{
    let exact = build_exact_service(workers.kit.clone());
    let screen = build_screen_service(workers.dictionaries, workers.kit, exact);
    (screen, workers.unmeasured, workers.trees)
}

/// Compare the borrowed worker view to the known five positions and two links of the fixture.
pub(crate) fn verify_corpus_file(file: &impl ScreenFile) -> Result<(), ReplayError> {
    let summary = ryo_tree::tree_read::types::FileSummary::from(file.tree());
    let complete = ProjectionCoverage::Complete;
    if summary.elements != Count::from(5_usize)
        || summary.nodes != Count::from(2_usize)
        || file.source() != ByteSlice::from(b"target alpha beta gamma".as_slice())
        || file.path() != SourcePath::from("src/mod_0000.src")
        || file.parse() != ParseRecovery::Whole
        || file.complete()
            != (Completeness {
                kinds: complete,
                fields: complete,
                words: complete,
            })
        || !file.field_words().is_empty()
        || !file.read_in_part().is_empty()
        || file.projection_domain(
            BindingNumber(Count::from(0_usize)),
            FrontierPlace {
                rule: RuleOrdinal::from(0_u32),
                input: InputNumber::from(0_usize),
            },
        ) != DomainDemand::Unneeded
    {
        return Err(ReplayError::new(
            "three-token worker view does not match its source",
        ));
    }
    let PositionWords::Projected([_, _, target, alpha, beta]) = file.words() else {
        return Err(ReplayError::new(
            "missing words for two nodes and three tokens",
        ));
    };
    for (word, bytes) in [
        (*target, b"target".as_slice()),
        (*alpha, b"alpha".as_slice()),
        (*beta, b"beta".as_slice()),
    ] {
        if file.test_text(word, |value| {
            if value == TextBytes::from(bytes) {
                WordMatch::Matches
            } else {
                WordMatch::Misses
            }
        }) != WordMatch::Matches
        {
            return Err(ReplayError::new(
                "projected word differs from the token spelling",
            ));
        }
    }
    for (relation, expected) in [
        (Relation::Function, 3_usize),
        (Relation::TokenLink, 2),
        (Relation::Comment, 0),
    ] {
        let Facts::Rows(reader) = file.facts(relation) else {
            return Err(ReplayError::new("missing fixture relation"));
        };
        let known = if expected == 0 {
            RowsKnown::NoRows
        } else {
            RowsKnown::Rows
        };
        if usize::from(reader.rows()) != expected || file.rows_known(relation) != known {
            return Err(ReplayError::new("fixture relation cardinality mismatch"));
        }
    }
    let mut visits = 0_usize;
    let scan = file.any_word(Relation::Function, ColumnNumber::from(1_u32), |word| {
        visits += 1;
        if word == ScreenWord::Known(*alpha) {
            WordMatch::Matches
        } else {
            WordMatch::Misses
        }
    });
    if scan != WordScan::Matched || visits != 2 {
        return Err(ReplayError::new(
            "name scan must stop at alpha, the second function",
        ));
    }
    Ok(())
}
