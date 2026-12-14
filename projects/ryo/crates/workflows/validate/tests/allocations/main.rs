//! DHAT heap-allocation scaling and zero-leak proof (N vs 4N distinct queries) for `ryo_validate`.

#![expect(
    clippy::expect_used,
    reason = "integration allocation test fails fast when query setup or validation fails"
)]

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::LanguagePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{FilePath, ProjectEntries};
use ryo_language::connection::concepts::language_connection::types::LanguageConnection;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::vocabulary::types::{LinkedNames, UnknownReasons};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::LowerEnv;
use ryo_plan::PartitionService;
use ryo_plan::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{LowerParts, LowerService};
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation,
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName},
};
use ryo_ryoql::syntax::types::RyoQlQuery;
use ryo_ryoql::{CheckEnv, CheckService, QueryView, SyntaxEnv, SyntaxService};
use ryo_validate::ValidateRequest;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::service::ValidationLanguagesService;
use ryo_validate::outbound::check::factory::ryoql as check_adapter;
use ryo_validate::outbound::judge::factory::plan as judge_adapter;

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// Distinct syntax kinds registered in the test language vocabulary.
const TEST_KINDS: &[&str] = &[
    "function_item",
    "struct_item",
    "enum_item",
    "trait_item",
    "impl_item",
    "call_expression",
    "field_expression",
    "let_declaration",
];

/// Zero-cost measurement kit for allocation proofs.
#[derive(Clone, Copy, Default)]
struct AllocOff;

impl Instruments for AllocOff {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Syntax environment for allocation scaling checks.
struct AllocSyntaxEnv;

impl SyntaxEnv for AllocSyntaxEnv {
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
    type Instruments = AllocOff;
}

/// Check environment for allocation scaling checks.
struct AllocCheckEnv;

impl CheckEnv for AllocCheckEnv {
    type Syntax = SyntaxService<AllocSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<AllocOff>;
    type Instruments = AllocOff;
    type Conditions = ryo_ryoql::ConditionSitesService<Self::Instruments>;
    type ObservationInputs = ryo_ryoql::ObservationInputsService<Self::Instruments>;
    type Validation =
        ryo_ryoql::ValidationService<Self::Catalog, Self::Operators, Self::Instruments>;
}

/// Lowering environment for allocation scaling checks.
struct AllocLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<AllocOff>,
    /// Recorder for merge and normalization.
    instruments: AllocOff,
}

impl LowerEnv for AllocLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<AllocOff>,
        ArgumentsService<AllocOff>,
        OperatorsService<
            ArgumentsService<AllocOff>,
            ParsersService<ArgumentsService<AllocOff>, AllocOff>,
            TextOpsService<
                ArgumentsService<AllocOff>,
                ParsersService<ArgumentsService<AllocOff>, AllocOff>,
                AllocOff,
            >,
            AllocOff,
        >,
        AllocOff,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<AllocOff>, AllocOff>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<AllocOff>,
    >;
    type Passes = PassesService<AllocOff>;
    type Partition = PartitionService<AllocOff>;
    type Instruments = AllocOff;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for AllocLowerEnv {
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

/// Language port carrying a multi-kind syntax vocabulary.
struct AllocLanguage(KindVocabularies);

impl LanguagePort for AllocLanguage {
    type Instruments = AllocOff;
    fn kind_vocabularies(&self) -> KindVocabularies {
        self.0.clone()
    }

    fn connections(&self) -> &[LanguageConnection<Self::Instruments>] {
        &[]
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }

    fn project(
        &self,
        _read: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _writer: &mut ryo_language::ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: Vec::new(),
        })
    }

    fn project_entries(&self, _read: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(Vec::new())
    }

    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

/// Heap delta observed over one validation batch while inputs remain live across the measurement window.
struct BatchDelta {
    /// Total bytes allocated during the batch.
    bytes: u64,
    /// Total heap blocks allocated during the batch.
    blocks: u64,
    /// Live bytes before the batch ran.
    before_bytes: usize,
    /// Live bytes after the batch completed (with `batch` still live).
    after_bytes: usize,
    /// Live blocks before the batch ran.
    before_blocks: usize,
    /// Live blocks after the batch completed (with `batch` still live).
    after_blocks: usize,
}

/// Builds `count` distinct valid requests varying bindings, kind filters, and hosted relation schemas.
fn build_batch(count: usize) -> Vec<ValidateRequest> {
    (0..count)
        .map(|index| {
            let kind = TEST_KINDS
                .get(index % TEST_KINDS.len())
                .copied()
                .expect("TEST_KINDS is non-empty");
            let rel_name = format!("extra_rel_{index}");
            let source = format!(
                "let nodes_{index} = select id, kind, file, span from \"syntax-tree\" where kind = \"{kind}\";\n\
                 let extra_{index} = select tag, score from \"{rel_name}\";\n\
                 let joined_{index} = select l.id, l.file, l.span, r.score from nodes_{index} as l join extra_{index} as r on l.kind = r.tag;\n\
                 emit joined_{index} subject file key(span);",
            );
            let query = RyoQlQuery::try_from(QueryView::from(source.as_str()))
                .expect("allocation query parses");
            ValidateRequest {
                observations: Vec::new(),
                text: query,
                named: Vec::new(),
                hosted: vec![HostedRelation {
                    name: HostRelationName::from(rel_name),
                    columns: vec![
                        HostedColumn {
                            name: HostColumnName::from(String::from("tag")),
                            kind: HostKind::Text,
                        },
                        HostedColumn {
                            name: HostColumnName::from(String::from("score")),
                            kind: HostKind::Number,
                        },
                    ],
                }],
            }
        })
        .collect()
}

/// Measures heap bytes, heap blocks, and exact retained live heap across `batch` without freeing `batch`.
fn measure_batch(validator: &impl ValidateUseCase, batch: &[ValidateRequest]) -> BatchDelta {
    let before = dhat::HeapStats::get();
    for request in batch {
        let report = validator
            .validate(request.clone())
            .expect("allocation benchmark query succeeds");
        assert!(
            u64::from(report.steps) > 0,
            "validated query must produce at least one plan step"
        );
        drop(report);
    }
    let after = dhat::HeapStats::get();
    BatchDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        before_bytes: before.curr_bytes,
        after_bytes: after.curr_bytes,
        before_blocks: before.curr_blocks,
        after_blocks: after.curr_blocks,
    }
}

fn build_alloc_lower() -> LowerService<AllocLowerEnv> {
    ryo_plan::factory::new(LowerParts {
        sessions: AllocLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), AllocOff),
            instruments: AllocOff,
        },
        expand: {
            let arguments = ArgumentsService::new(AllocOff);
            let parsers = ParsersService::new(arguments.clone(), AllocOff);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), AllocOff);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, AllocOff);
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), AllocOff),
                arguments,
                calls,
                AllocOff,
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), AllocOff),
            AllocOff,
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(AllocOff),
        ))
        .typing(),
        passes: PassesService::new(AllocOff),
        partition: PartitionService::new(AllocOff),
        instruments: AllocOff,
    })
    .lower()
}

#[test]
fn validate_allocations_scale_linearly_n_vs_4n() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let check_svc = CheckService::<AllocCheckEnv>::new(
        build_alloc_syntax(),
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), AllocOff),
        ryo_ryoql::ConditionSitesService::new(AllocOff),
        ryo_ryoql::ObservationInputsService::new(AllocOff),
        ryo_ryoql::ValidationService::new(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), AllocOff),
            AllocOff,
        ),
        AllocOff,
    );
    let lower_svc = build_alloc_lower();
    let vocab = KindVocabularies(vec![KindVocabulary {
        language: LanguageName::from(String::from("demo")),
        kinds: TEST_KINDS
            .iter()
            .map(|word| KindWord::from((*word).to_owned()))
            .collect(),
        fields: Vec::new(),
        fixed: Vec::new(),
    }]);
    let validator = ryo_validate::factory::new(
        check_adapter(check_svc, AllocOff),
        judge_adapter(lower_svc, AllocOff),
        ValidationLanguagesService::new(AllocLanguage(vocab), AllocOff),
        AllocOff,
    );

    // Warm up one call so any lazy one-time global allocator setup is excluded.
    let warmup = build_batch(1);
    let _warmup_delta = measure_batch(&validator, &warmup);
    drop(warmup);

    // Construct both input batches before entering any measured window and keep them alive until after.
    let small_batch = build_batch(8);
    let quad_batch = build_batch(32);

    let small = measure_batch(&validator, &small_batch);
    let quad = measure_batch(&validator, &quad_batch);

    drop(small_batch);
    drop(quad_batch);

    assert!(
        small.bytes > 0,
        "expected measurable allocations for N queries"
    );
    assert!(
        small.blocks > 0,
        "expected measurable allocation blocks for N queries"
    );
    assert_eq!(
        small.after_bytes, small.before_bytes,
        "validate must retain zero live heap bytes across N calls"
    );
    assert_eq!(
        small.after_blocks, small.before_blocks,
        "validate must retain zero live heap blocks across N calls"
    );
    assert_eq!(
        quad.after_bytes, quad.before_bytes,
        "validate must retain zero live heap bytes across 4N calls"
    );
    assert_eq!(
        quad.after_blocks, quad.before_blocks,
        "validate must retain zero live heap blocks across 4N calls"
    );

    // 4N distinct workload must scale linearly: within [3.0x, 4.5x] of N for both bytes and blocks.
    assert!(
        quad.bytes >= small.bytes * 3,
        "bytes scaled sublinearly (work did not grow with 4N): N={}, 4N={}",
        small.bytes,
        quad.bytes
    );
    assert!(
        quad.bytes * 2 <= small.bytes * 9,
        "bytes grew superlinearly: N={}, 4N={}",
        small.bytes,
        quad.bytes
    );
    assert!(
        quad.blocks >= small.blocks * 3,
        "blocks scaled sublinearly (work did not grow with 4N): N={}, 4N={}",
        small.blocks,
        quad.blocks
    );
    assert!(
        quad.blocks * 2 <= small.blocks * 9,
        "blocks grew superlinearly: N={}, 4N={}",
        small.blocks,
        quad.blocks
    );
}

/// Assemble the syntax grammar for the allocation fixture.
const fn build_alloc_syntax() -> SyntaxService<AllocSyntaxEnv> {
    SyntaxService::new(
        ryo_ryoql::ProgramTextService::new(
            ryo_ryoql::ProgramLineService::new(
                ryo_ryoql::QuerySyntaxService::new(
                    ryo_ryoql::QueryTokensService::new(AllocOff),
                    AllocOff,
                ),
                ryo_ryoql::QueryTokensService::new(AllocOff),
                AllocOff,
            ),
            ryo_ryoql::ProgramIdentityService::new(AllocOff),
            AllocOff,
        ),
        AllocOff,
    )
}
