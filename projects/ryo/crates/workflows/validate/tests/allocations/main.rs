//! DHAT heap-allocation scaling and zero-leak proof (N vs 4N distinct queries) for `ryo_validate`.

#![expect(
    clippy::expect_used,
    reason = "integration allocation test fails fast when query setup or validation fails"
)]
use dhat::{Alloc, HeapStats, Profiler};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use language_fake::{StubProject, StubWalk};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{FilePath, ProjectEntries};
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::vocabulary::types::{LinkedNames, UnknownReasons};
use ryo_language::connection::types::LanguageConnection;
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation, KindVocabularies,
    KindVocabulary, KindWord, LanguageName,
};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
use std::io::Result as IoResult;

#[path = "../support/language/fake.rs"]
mod language_fake;
#[path = "../support/runtime/factory.rs"]
mod runtime_factory;

/// Count every allocation in the isolated process.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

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

/// Language port carrying a multi-kind syntax vocabulary.
struct AllocLanguage(KindVocabularies);

impl LanguagePortServicePort for AllocLanguage {
    type Walk = StubWalk;
    type Project = StubProject;
    type Instruments = AllocOff;
    fn kind_vocabularies(&self) -> KindVocabularies {
        self.0.clone()
    }

    fn connections(&self) -> &[LanguageConnection<StubWalk, StubProject>] {
        &[]
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }

    fn project(
        &self,
        _read: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _writer: &mut ProjectFileRows,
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
            let query = runtime_factory::parse_query(source.as_str())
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
    let before = HeapStats::get();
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
    let after = HeapStats::get();
    BatchDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        before_bytes: before.curr_bytes,
        after_bytes: after.curr_bytes,
        before_blocks: before.curr_blocks,
        after_blocks: after.curr_blocks,
    }
}

/// Validate distinct batches while measuring both retention and total heap traffic.
fn assert_linear_validation(batch_size: usize) {
    let _profiler = Profiler::builder().testing().build();
    let check_svc = runtime_factory::check_service(AllocOff);
    let lower_svc = runtime_factory::lower_service(AllocOff);
    let vocab = KindVocabularies(vec![KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("demo")),
        kinds: TEST_KINDS
            .iter()
            .map(|word| KindWord::from((*word).to_owned()))
            .collect(),
        fields: Vec::new(),
        fixed: Vec::new(),
    }]);
    let validator =
        ryo_validate::factory::new(check_svc, lower_svc, AllocLanguage(vocab), AllocOff);

    // Warm up one call so any lazy one-time global allocator setup is excluded.
    let warmup = build_batch(1);
    let _warmup_delta = measure_batch(&validator, &warmup);
    drop(warmup);

    // Construct both input batches before entering any measured window and keep them alive until after.
    let small_batch = build_batch(batch_size);
    let quad_batch = build_batch(batch_size * 4);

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

ryo_replay::allocation_cases! {
    fn validate_allocations_scale_linearly_n_vs_4n() {
        assert_linear_validation(8);
    }
}

fn main() -> IoResult<()> {
    ryo_replay::run_allocations(&[ALLOCATION_CASES])
}
