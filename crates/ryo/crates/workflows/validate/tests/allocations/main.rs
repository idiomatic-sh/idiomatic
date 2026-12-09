//! DHAT heap-allocation scaling proof (N vs 4N queries) for `ryo_validate`.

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
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{LowerParts, LowerService};
use ryo_relations::{
    CatalogService, DescriptionService, KindVocabularies, KindVocabulary, KindWord, LanguageName,
    RowWriter, TermsService,
};
use ryo_ryoql::syntax::types::RyoQlQuery;
use ryo_ryoql::{CheckEnv, CheckService, QueryView, SyntaxEnv, SyntaxService};
use ryo_validate::ValidateRequest;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidatePorts, ValidateUseCaseImpl};
use ryo_validate::outbound::check::factory::ryoql as check_adapter;
use ryo_validate::outbound::judge::factory::plan as judge_adapter;

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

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
    type Instruments = AllocOff;
}

/// Check environment for allocation scaling checks.
struct AllocCheckEnv;

impl CheckEnv for AllocCheckEnv {
    type Syntax = SyntaxService<AllocSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<AllocOff>;
    type Instruments = AllocOff;
}

/// Lowering environment for allocation scaling checks.
struct AllocLowerEnv;

impl LowerEnv for AllocLowerEnv {
    type Compare = CompareService<AllocOff>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<AllocOff>;
    type Passes = PassesService<AllocOff>;
    type Partition = PartitionService<AllocOff>;
    type Instruments = AllocOff;
}

/// Language port carrying one syntax kind vocabulary.
struct AllocLanguage(KindVocabularies);

impl LanguagePort for AllocLanguage {
    fn kind_vocabularies(&self) -> KindVocabularies {
        self.0.clone()
    }

    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }

    fn project(
        &self,
        _read: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _writer: &mut dyn RowWriter,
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

/// Heap delta observed over one validation batch.
struct BatchDelta {
    /// Total bytes allocated during the batch.
    bytes: u64,
    /// Total heap blocks allocated during the batch.
    blocks: u64,
    /// Net live bytes retained after the batch finished.
    leaked: usize,
}

/// Builds a batch of `count` identical valid requests outside the measured section.
fn build_batch(count: usize) -> Vec<ValidateRequest> {
    let query = RyoQlQuery::try_from(QueryView::from(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ))
    .expect("allocation query parses");
    vec![
        ValidateRequest {
            observations: Vec::new(),
            text: query,
            named: Vec::new(),
            hosted: Vec::new(),
        };
        count
    ]
}

/// Measures total heap bytes, total heap blocks, and retained live bytes for `batch`.
fn measure_batch(validator: &impl ValidateUseCase, batch: Vec<ValidateRequest>) -> BatchDelta {
    let before = dhat::HeapStats::get();
    for request in batch {
        let report = validator
            .validate(request)
            .expect("allocation benchmark query succeeds");
        assert!(
            u64::from(report.steps) > 0,
            "validated query must produce at least one plan step"
        );
    }
    let after = dhat::HeapStats::get();
    BatchDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        leaked: after.curr_bytes.saturating_sub(before.curr_bytes),
    }
}

#[test]
fn validate_allocations_scale_linearly_n_vs_4n() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let check_svc = CheckService::<AllocCheckEnv>::new(
        SyntaxService::new(AllocOff),
        CatalogService,
        OperatorCatalogService::new(AllocOff),
        AllocOff,
    );
    let lower_svc = LowerService::<AllocLowerEnv>::new(LowerParts {
        compare: CompareService::new(AllocOff),
        catalog: CatalogService,
        description: DescriptionService,
        terms: TermsService,
        operators: OperatorCatalogService::new(AllocOff),
        passes: PassesService::new(AllocOff),
        partition: PartitionService::new(AllocOff),
        instruments: AllocOff,
    });
    let validator = ValidateUseCaseImpl::<ValidatePorts<_, _, _, _>>::new(
        check_adapter(check_svc, AllocOff),
        judge_adapter(lower_svc, AllocOff),
        AllocLanguage(KindVocabularies(vec![KindVocabulary {
            language: LanguageName::from(String::from("demo")),
            kinds: vec![KindWord::from(String::from("function_item"))],
            fields: Vec::new(),
            fixed: Vec::new(),
        }])),
        AllocOff,
    );

    // Warm up one call so any lazy one-time global allocator setup is excluded.
    let warmup = build_batch(1);
    let _warmup_delta: BatchDelta = measure_batch(&validator, warmup);

    let small_batch = build_batch(8);
    let quad_batch = build_batch(32);

    let small = measure_batch(&validator, small_batch);
    let quad = measure_batch(&validator, quad_batch);

    assert!(
        small.bytes > 0,
        "expected measurable allocations for N queries"
    );
    assert!(
        small.blocks > 0,
        "expected measurable allocation blocks for N queries"
    );
    assert_eq!(
        small.leaked, 0,
        "validate must retain zero heap state across N calls"
    );
    assert_eq!(
        quad.leaked, 0,
        "validate must retain zero heap state across 4N calls"
    );

    // 4N workload must scale linearly (<= 4.5x of N for both bytes and block count).
    assert!(
        quad.bytes * 2 <= small.bytes * 9,
        "bytes grew superlinearly: N={}, 4N={}",
        small.bytes,
        quad.bytes
    );
    assert!(
        quad.blocks * 2 <= small.blocks * 9,
        "blocks grew superlinearly: N={}, 4N={}",
        small.blocks,
        quad.blocks
    );
}
