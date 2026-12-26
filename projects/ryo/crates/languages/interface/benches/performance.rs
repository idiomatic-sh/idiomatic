//! Register language interface replays across the four-corpus matrix and Divan growth workloads.

use author_requests::{
    AdoptionReplay, Binary64Replay, CompleteNameReplay, FlowEdgeReplay, FlowStepReplay, NoteReplay,
    ReopenReplay, TargetReplay, TokenReplay,
};
use divan::{Bencher, Divan};
use file_roles::{BindingReplay, FileRoleReplay};
use instrumentation::{Instruments, Off};
use kind_requests::KindReplay;
use numbered_fake::BatchWalkFactory;
use project_requests::{ReceiptReplay, StateReplay};
use ryo_language::author::concepts::diagnostics;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::{LanguageConnection, RenderSupport};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::parse_memory::errors::{
    NamingContractError, ParseMemoryError, ScratchShrinkError,
};
use ryo_language::walk::concepts::parse_memory::factory as memory_factory;
use ryo_language::walk::concepts::parse_memory::interface::ParseMemoryServicePort as _;
use ryo_language::walk::concepts::parse_memory::types::{
    BrokenManifestProbe, ParseMemoryMultiplier, ParseMemoryReport, ScratchShrinkReport,
};
use ryo_language::walk::concepts::parse_memory::types::{
    HeapBytes, ParseMemorySample, ScratchShrinkSample,
};

use ryo_language::author::types::{PrimaryFileRole, ProjectDependencies};
use ryo_language::connection::concepts::fixed;
use ryo_language::project::interface::ProjectServicePort;
use ryo_language::walk::concepts::bound_walk::interface::BoundWalkServicePort as _;
use ryo_language::walk::interface::WalkServicePort as _;
use ryo_relations::catalog::types::Column;
use ryo_replay::ComponentKit;
use ryo_table::table::types::Count;

use author_replay::{AuthorReplay, DiagnosticsReplay, KeyReplay};
use connection_requests::{
    ColumnReplay, FillReplay, FixedReplay, LinkedVocabularyReplay, RegistrationReplay,
};
use ryo_language::author::concepts::builders::interface::BuildersServicePort as _;
use ryo_language::walk::concepts::lexical_scope;
use ryo_language::ByteSpan;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as _;
use ryo_language::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::concepts::keys::types::RetainedKeyIndex;
use ryo_language::author::concepts::shapes::types::ShapeIndex;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::concepts::targets::interface::TargetsServicePort as _;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::author::types::{ByteSlice, SourcePath};

use ryo_replay::{ReplayError, Suite};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_table::table::types::{NameText, Offset, Position};
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::trees::interface::TreesServicePort as FileTrees;
use std::io::{BufRead, Error as IoError, ErrorKind, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::{hint, io};
use suites::author::{PrefixReplay, ShapeReplay};
use suites::connection::ConnectionReplay;
use suites::lexical_scope::LexicalScopeReplay;
use suites::project::{
    AppendReplay, CandidateReplay, DeliveryReplay, EntriesReplay, FileRowsReplay, ProjectReplay,
};
use suites::walk::{NumberedReplay, VisitReplay, VocabularyReplay, WalkReplay};
use suites::{author, connection, project, walk};
use walk_requests::{
    KeyReplay as WalkRequestsKeyReplay, ParseMemoryReplay, ScratchInput, ScratchReplay,
};

/// Independent author service requests.
#[path = "../tests/support/author/factory.rs"]
mod author_requests;
/// Adapter for captured connection and language-port requests.
#[path = "../tests/support/connection/fake.rs"]
mod connection_fake;
#[path = "../tests/support/connection/recorder.rs"]
mod connection_requests;
/// Captured paths for project file classification.
#[path = "../tests/support/linked/factory.rs"]
mod file_roles;
/// Direct requests for the shared grammar collector.
#[path = "../tests/support/kinds/factory.rs"]
mod kind_requests;
/// Shared language fixture decoder.
#[path = "../tests/support/language/factory.rs"]
mod language_capture;
/// Adapter for captured manifest inventories.
#[path = "../tests/support/linked/fake.rs"]
mod linked_fake;
/// Adapter for captured numbered walks.
#[path = "../tests/support/numbered/fake.rs"]
mod numbered_fake;
/// Project request backing storage for replay and growth workloads.
#[path = "../tests/support/project/factory.rs"]
mod project_requests;
/// Local pooled `Tables` / `TableFill` mock for benchmark and replay suites.
#[expect(
    clippy::panic,
    reason = "local test double fails loudly on unimplemented Tables methods or broken invariants"
)]
#[path = "../tests/support/tables/fake.rs"]
mod store_table;
/// Replay cases and Divan workloads for language services.
mod suites;
/// Worker-bound walk and contract requests.
#[path = "../tests/support/walk/factory.rs"]
mod walk_requests;

/// The measurement operations present in a complete growth run.
const OPERATIONS: [&str; 4] = [
    "author/build_and_index",
    "connection/fill_and_read",
    "walk/visit_batch",
    "project/resolve_manifests",
];

/// Base size for synthetic growth arms (`SIZE` and `4 * SIZE`).
const SIZE: u32 = 64_u32;

/// Number of low address bytes covered by the stock-worker stack-placement control.
const STACK_WINDOW: usize = 4096_usize;

/// A live stack marker on a 16-byte boundary whose size shifts the recursive frame stride.
#[repr(align(16))]
struct StackPad<const BYTES: usize>([u8; BYTES]);

/// Replay the borrowed receipt and independently timed exact path lookups.
fn replay_project_context(suite: &mut Suite) -> Result<(), ReplayError> {
    let context = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project_context");
    suite.run::<ReceiptReplay>(context.join("receipt/case.toml"))?;
    // Each lookup has its own production clock and independent answer.
    for case in [
        "state",
        "state_directory",
        "state_duplicate",
        "state_absent",
    ] {
        suite.run::<StateReplay>(context.join(case).join("case.toml"))?;
    }
    Ok(())
}

/// Compose the word service on the selected worker kit before measurement.
fn symbols<I>(kit: I) -> (I, impl Dictionaries<Instruments = I>)
where
    I: Instruments,
{
    let dictionaries = fixture_symbols::new(kit.clone());
    (kit, dictionaries)
}
/// Replay all four language interface services across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/language");
    let mut suite = Suite::from_env(io::stdout())?;
    let roles = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file_roles");
    suite.run::<FileRoleReplay<true>>(roles.join("manifest/case.toml"))?;
    suite.run::<FileRoleReplay<false>>(roles.join("suffix/case.toml"))?;
    replay_project_context(&mut suite)?;
    // Check each selected service through its output, timing only its constructor.
    let inputs = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project_inputs");
    suite.run::<FileRoleReplay<true, true>>(inputs.join("files/case.toml"))?;
    suite.run::<BindingReplay>(inputs.join("files/case.toml"))?;
    suite.run::<BindingReplay<true>>(inputs.join("files/case.toml"))?;
    suite.run::<StateReplay<true>>(inputs.join("context/case.toml"))?;
    suite.run::<KindReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/author/kind_names/case.toml"),
    )?;
    suite.run_corpus_matrix_with::<DiagnosticsReplay, _>(&subject_dir, |kit| {
        bindings(kit.at_point("language.diagnostics.rows"))
    })?;
    suite.run_corpus_matrix::<ShapeReplay<true>>(&subject_dir)?;
    suite.run_corpus_matrix::<ShapeReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<ShapeReplay<false, true>>(&subject_dir)?;
    suite.run_corpus_matrix::<KeyReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<KeyReplay<true>>(&subject_dir)?;
    suite.run::<TargetReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/author/relative_target/case.toml"),
    )?;
    suite.run::<NoteReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/author/indexed_note/case.toml"),
    )?;
    suite.run::<ReopenReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/author/reopen_table/case.toml"),
    )?;
    suite.run_with::<Binary64Replay, _>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/author/negative_zero/case.toml"),
        |kit| {
            fixture_inputs::decoded(kit.at_point(
                "ryo_language::author::concepts::decoded::service::Binary64Writer.binary64_text",
            ))
        },
    )?;
    suite.run::<CompleteNameReplay<true>>(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/author/duplicate_name/case.toml"),
    )?;
    suite.run::<CompleteNameReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/author/duplicate_name/case.toml"),
    )?;
    suite.run::<AdoptionReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/author/adoption/case.toml"),
    )?;
    suite.run::<TokenReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/author/direct_token/case.toml"),
    )?;
    suite.run::<FlowStepReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/author/flow_step/case.toml"),
    )?;
    suite.run::<FlowEdgeReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/author/flow_edge/case.toml"),
    )?;
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/utf8");
    suite.run::<PrefixReplay<0>>(sources.join("complete/case.toml"))?;
    suite.run::<PrefixReplay<1>>(sources.join("invalid/case.toml"))?;
    suite.run::<PrefixReplay<2>>(sources.join("empty/case.toml"))?;
    suite.run_corpus_matrix::<AuthorReplay>(&subject_dir)?;
    replay_walks(&mut suite, &subject_dir)?;
    suite.run_corpus_matrix_with::<ProjectReplay, _>(
        &subject_dir,
        |kit| move |project| ryo_language::link!(@project project,kit.clone(),author_fixture::measured_table(kit)),
    )?;
    suite.run_corpus_matrix_with::<FileRowsReplay,_>(&subject_dir,|kit|move |project|ryo_language::link!(@project project,kit.at_point("language.project.file_rows"),author_fixture::measured_table(kit.at_point("language.project.file_rows"))))?;
    suite.run_corpus_matrix_with::<DeliveryReplay, _>(&subject_dir, |kit| {
        move |operation, project| linked_fake::binding(&kit, "delivery", operation, project)
    })?;
    suite.run_corpus_matrix_with::<AppendReplay,_>(&subject_dir,|kit|move |project|ryo_language::link!(@project project,kit.at_point("language.project.append"),author_fixture::measured_table(kit.at_point("language.project.append"))))?;
    suite.run_corpus_matrix_with::<CandidateReplay<true>, _>(&subject_dir, |kit| {
        move |operation, project| linked_fake::binding(&kit, "entries", operation, project)
    })?;
    suite.run_corpus_matrix_with::<CandidateReplay<false>, _>(&subject_dir, |kit| {
        move |operation, project| linked_fake::binding(&kit, "entries", operation, project)
    })?;
    suite.run_corpus_matrix_with::<EntriesReplay, _>(&subject_dir, |kit| {
        move |operation, project| linked_fake::binding(&kit, "entries", operation, project)
    })?;
    suite.finish()
}

/// Exercise the shared arena-indexed lexical scope service replay.
fn replay_lexical_scope(suite: &mut Suite, linked: &Path) -> Result<(), ReplayError> {
    let span = ByteSpan { start: Offset::from(0_u32), end: Offset::from(100_u32) };
    suite.run_with::<LexicalScopeReplay, _>(linked.join("lexical_scope/case.toml"), |kit| {
        lexical_scope::factory::new(kit.at_point("ryo_language::walk::concepts::lexical_scope::service::LexicalScopeService.query"), span)
    })
}

/// Exercise linked workers, demand dispatch and single-file visits with their own recording kits.
fn replay_walks(suite: &mut Suite, subject_dir: &Path) -> Result<(), ReplayError> {
    let linked = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/linked");
    suite.run_with::<FixedReplay, _>(linked.join("fixed/case.toml"), |kit| {
        fixed::factory::new(
            kit.at_point("ryo_language::connection::concepts::fixed::service::FixedService.fixed"),
        )
    })?;
    replay_lexical_scope(suite, &linked)?;
    let registration = |kit: ComponentKit| {
        let (kit, dictionaries, trees) = bindings(kit);
        let project_kit = kit.clone();
        let tree_kit = kit.clone();
        let tree_symbols = dictionaries.clone();
        let tree_storage = trees.clone();
        (
            kit.clone(),
            move || connection_fake::grammar_walk(tree_kit, tree_symbols, tree_storage),
            move || connection_fake::fact_walk(kit, dictionaries, trees),
            move || ryo_language::link!(@project connection_fake::ConnProject,project_kit.clone(),author_fixture::measured_table(project_kit.clone())),
        )
    };
    suite.run_with::<RegistrationReplay, _>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/linked/registration/case.toml"),
        |kit| registration(kit.at_point("language.connection.register")),
    )?;
    suite.run_with::<LinkedVocabularyReplay<true>, _>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/linked/projection/case.toml"),
        |kit| {
            (registration(kit.at_point(
                "ryo_language::connection::concepts::vocabulary::service::VocabularyExport.project",
            )),connection_requests::linked_port)
        },
    )?;
    suite.run_with::<LinkedVocabularyReplay<false>, _>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/linked/vocabularies/case.toml"),
        |kit| {
            (
                registration(kit.at_point("language.linked_vocabularies")),
                connection_requests::linked_port,
            )
        },
    )?;
    suite.run_corpus_matrix_with::<ConnectionReplay, _>(subject_dir, |kit| {
        let (kit, dictionaries, trees) = bindings(kit);
        let diagnostics = diagnostics::factory::new(
            kit.clone(),
            dictionaries.clone(),
            connection_factory::cells(),
        );
        (kit, dictionaries, trees, diagnostics)
    })?;
    suite.run_corpus_matrix_with::<FillReplay, _>(subject_dir, |kit| {
        let (kit, dictionaries) = symbols(kit.at_point("language.fill.token_link"));
        (kit, dictionaries, store_table::open_worker(Off))
    })?;
    suite.run_corpus_matrix_with::<ColumnReplay, _>(subject_dir, |kit| {
        let (kit, dictionaries) = symbols(kit.at_point("language.columns.submit"));
        (kit, dictionaries, store_table::open_worker(Off))
    })?;
    suite.run_corpus_matrix_with::<WalkReplay, _>(subject_dir, |kit| {
        (kit.clone(), move |workers| walk::bind(kit, workers))
    })?;
    suite.run_corpus_matrix_with::<VocabularyReplay<true>, _>(subject_dir, |kit| {
        bindings(kit.at_point(
            "ryo_language::walk::concepts::registrar::service::RegistrarService.symbol_table",
        ))
    })?;
    suite.run_corpus_matrix_with::<VocabularyReplay, _>(subject_dir, |kit| {
        bindings(kit.at_point("language.vocabulary.freeze"))
    })?;
    suite.run::<WalkRequestsKeyReplay>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/walk/keyed_fill/case.toml"),
    )?;
    suite.run_with::<ParseMemoryReplay, _>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/walk/parse_memory/case.toml"),
        |kit| (kit, memory_language),
    )?;
    suite.run_with::<ScratchReplay, _>(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/walk/scratch_shrink/case.toml"),
        |kit| (kit, memory_language),
    )?;
    suite.run_corpus_matrix_with::<VisitReplay<false>, _>(subject_dir, |kit| {
        let kit = kit.at_point("language.token_words");
        (kit.clone(), move |workers| walk::bind(kit, workers))
    })?;
    suite.run_corpus_matrix_with::<NumberedReplay, _>(subject_dir, |kit| {
        let kit = kit.at_point("language.walk");
        (kit.clone(), move |workers| walk::bind(kit, workers))
    })?;
    suite.run_corpus_matrix_with::<VisitReplay<true>, _>(subject_dir, |kit| {
        let kit = kit.at_point("language.numbered_visit");
        (kit.clone(), move |workers| walk::bind(kit, workers))
    })?;
    Ok(())
}

/// Time language author element building, symbol interning, shapes, keys, targets, and decoded floats.
#[divan::bench(name = "author/build_and_index", args = [SIZE, 4 * SIZE])]
fn bench_author_build_and_index(bencher: Bencher<'_, '_>, count: u32) {
    let (source_buf, spans) = language_capture::growth_source(count);
    let total_end = Offset::from(u32::try_from(source_buf.len()).unwrap_or(u32::MAX));
    let mut elements = Elements::default();
    let mut symbols = Symbols::default();
    let mut shapes = ShapeIndex::default();
    let mut keys: RetainedKeyIndex<Position, u32> = RetainedKeyIndex::default();

    bencher.bench_local(|| {
        let builders = author_fixture::writer(Off);
        let source = ByteSlice::from(source_buf.as_slice());
        {
            let mut table = builders.table_builder(&mut elements, &mut symbols, source);
            builders.enter_node(&mut table, KindBits::from(0_u16), Offset::from(0_u32));
            for &(start, end) in &spans {
                builders.enter_node(&mut table, KindBits::from(1_u16), Offset::from(start));
                builders.token(
                    &mut table,
                    KindBits::from(2_u16),
                    Offset::from(start),
                    Offset::from(end),
                );
                builders.leave_node(&mut table, Offset::from(end));
            }
            builders.leave_node(&mut table, total_end);
        }
        let (classed, distinct) = author::index_shapes_and_keys(&elements, &mut shapes, &mut keys);
        let target_svc = ryo_language::author::concepts::targets::factory::new(Off);
        let decoded_svc = fixture_inputs::decoded(Off);
        let mut float_buf = FloatBuffer::default();
        let mut resolved_len = 0_usize;
        for idx in 0_usize..spans.len() {
            let resolved = target_svc.resolve_target(
                SourcePath::from("src/module/file.py"),
                WrittenTarget(NameText::from("../common/util.py")),
            );
            resolved_len = resolved_len.saturating_add(resolved.as_ref().len());
            let bits = FloatBits::from(0.5_f64.to_bits());
            let formatted = decoded_svc.binary64_text(bits, &mut float_buf);
            resolved_len = resolved_len
                .saturating_add(<&str>::from(formatted).len())
                .saturating_add(idx & 1_usize);
        }
        let _observed = hint::black_box((classed, distinct, resolved_len));
    });
}

/// Time `ConnectionService` `fill` and `named` writes backed by local pooled mock tables.
#[divan::bench(name = "connection/fill_and_read", args = [SIZE, 4 * SIZE])]
fn bench_connection_fill_and_read(bencher: Bencher<'_, '_>, count: u32) {
    connection::fill_and_read(bencher, count);
}

/// Time `NumberedWalk` single-parse batch visits into `FileTree`, `Symbols`, and local pooled mock tables.
#[divan::bench(name = "walk/visit_batch", args = [SIZE, 4 * SIZE])]
fn bench_walk_visit_batch(bencher: Bencher<'_, '_>, count: u32) {
    walk::visit_batch(bencher, count);
}

/// Time `LinkedProject` manifest reads (`reads!`), entries, and per-file `file_rows`.
#[divan::bench(name = "project/resolve_manifests", args = [SIZE, 4 * SIZE])]
fn bench_project_resolve_manifests(bencher: Bencher<'_, '_>, count: u32) {
    project::resolve_manifests(bencher, count);
}

/// Captures the standard Divan report without wrapping a second clock around measured work.
fn divan_report(program: &Path, samples: u32) -> IoResult<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(IoError::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(IoError::other)
}

/// Print both the Divan table and its per-element scaling costs.
fn measure(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(&OPERATIONS, &table, SIZE, &mut output)
}

/// Keep each recursive frame alive until the stock registration returns.
#[inline(never)]
fn positioned<const BYTES: usize>(depth: u8, action: &mut dyn FnMut()) {
    let pad = hint::black_box(StackPad([0_u8; BYTES]));
    if depth == 0_u8 {
        hint::black_box(action)();
    } else {
        positioned::<BYTES>(depth - 1_u8, action);
    }
    let _kept = hint::black_box(&pad);
}

/// Observe the live marker in the frame calling native Divan, in both probe and run modes.
#[inline(never)]
fn invoke_divan(divan: &Divan, target: Option<usize>) -> IoResult<usize> {
    let marker = StackPad([0_u8; 16]);
    let address = std::ptr::from_ref(hint::black_box(&marker.0)).addr() % STACK_WINDOW;
    if let Some(expected) = target {
        if address != expected {
            return Err(IoError::other(
                "native caller did not reach the calibrated stack position",
            ));
        }
        divan.run_benches();
    }
    let _kept = hint::black_box(&marker);
    Ok(address)
}

/// Probe and run through identical stack and clock call paths.
#[inline(never)]
fn run_at<const BYTES: usize>(
    depth: u8,
    target: Option<usize>,
    divan: &Divan,
) -> IoResult<(usize, u128)> {
    let mut result = Err(IoError::other("native stack callback missing"));
    positioned::<BYTES>(depth, &mut || {
        let timed = ryo_replay::sample(|| invoke_divan(divan, target));
        result = timed
            .output
            .map(|address| (address, timed.elapsed.wall.as_nanos()));
    });
    result
}

/// Reach the target aligned stack residue and attest the invocation.
fn reach_position<const BYTES: usize>(target: usize, divan: &Divan) -> IoResult<bool> {
    let initial = run_at::<BYTES>(0_u8, None, divan)?.0;
    let next = run_at::<BYTES>(1_u8, None, divan)?.0;
    let stride = (next + STACK_WINDOW - initial) % STACK_WINDOW;
    if stride % 32_usize != 16_usize {
        return Ok(false);
    }
    let Some(depth) = (0_u8..=u8::MAX)
        .find(|depth| (initial + usize::from(*depth) * stride) % STACK_WINDOW == target)
    else {
        return Ok(false);
    };
    let (observed, wall) = run_at::<BYTES>(depth, Some(target), divan)?;
    writeln!(io::stdout(), "GROWTH_FINISHED\t{wall}\t{observed}\t{BYTES}")?;
    io::stdout().flush()?;
    Ok(true)
}

/// Execute the stock-worker schedule protocol over `input`.
fn run_stock_worker(input: impl BufRead) -> IoResult<()> {
    let large = SIZE
        .checked_mul(4_u32)
        .ok_or_else(|| IoError::other("invalid native input sizes"))?;
    let root = env!("CARGO_CRATE_NAME");
    writeln!(
        io::stderr(),
        "GROWTH_READY\t{SIZE}\t{}",
        OPERATIONS.join("\t")
    )?;
    for line in input.lines() {
        let line = line?;
        if line == "end" {
            return Ok(());
        }
        let mut fields = line.split('\t');
        let name = fields
            .next()
            .filter(|candidate| OPERATIONS.contains(candidate))
            .ok_or_else(|| IoError::other("unknown stock registration"))?;
        let mut next_u32 = || {
            fields
                .next()
                .ok_or_else(|| IoError::other("missing stock argument"))?
                .parse::<u32>()
                .map_err(IoError::other)
        };
        let requested = next_u32()?;
        let batch = next_u32()?;
        let samples = next_u32()?;
        let position = usize::try_from(next_u32()?).map_err(IoError::other)?;
        if ![SIZE, large].contains(&requested)
            || batch == 0_u32
            || samples == 0_u32
            || batch.checked_mul(samples).is_none()
            || position >= STACK_WINDOW
            || !position.is_multiple_of(16_usize)
            || fields.next().is_some()
        {
            return Err(IoError::other(
                "invalid stock workload dimensions or position",
            ));
        }
        let mut divan = Divan::default().sample_count(samples).sample_size(batch);
        for other in OPERATIONS {
            for other_size in [SIZE, large] {
                if (other, other_size) != (name, requested) {
                    divan = divan.skip_exact(format!("{root}::{other}::{other_size}"));
                }
            }
        }
        writeln!(
            io::stdout(),
            "GROWTH_NATIVE\t{name}\t{requested}\t{batch}\t{samples}\t{position}"
        )?;
        if !reach_position::<17_usize>(position, &divan)?
            && !reach_position::<33_usize>(position, &divan)?
        {
            return Err(IoError::other("unsupported native stack frame alignment"));
        }
    }
    Err(IoError::new(
        ErrorKind::UnexpectedEof,
        "stock schedule missing end marker",
    ))
}

/// Run the four-corpus replay matrix and Divan growth report by default.
fn main() -> IoResult<()> {
    let args: Vec<_> = ryo_replay::bench_args(std::env::args().skip(1)).collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            let samples = count.parse::<u32>().map_err(IoError::other)?;
            Divan::default().sample_count(samples).run_benches();
        }
        [flag] if flag == "--stock-worker" => {
            run_stock_worker(io::stdin().lock())?;
        }
        [flag, reference] if flag == "--compare-growth" => {
            let program = std::env::current_exe()?.canonicalize()?;
            let reference = Path::new(reference).canonicalize()?;
            if reference == program {
                return Err(IoError::other("choose a separate reference bench"));
            }
            let mut output = io::stdout().lock();
            writeln!(
                output,
                "package={} reference={} candidate={}",
                env!("CARGO_PKG_NAME"),
                reference.display(),
                program.display()
            )?;
            ryo_replay::report::compare_with_two_percent_scaling(
                &OPERATIONS,
                SIZE,
                |samples| divan_report(&reference, samples),
                |samples| divan_report(&program, samples),
                &mut output,
            )?;
        }
        [flag, ..] if flag == "--compare-growth" || flag.starts_with("--compare-growth=") => {
            return Err(IoError::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(IoError::other)?)?;
        }
        [] => {
            let cases = replay().map_err(IoError::other);
            let measurements = measure(3_u32);
            cases.and(measurements)?;
        }
        _ if ryo_replay::selected_from_args(&args) => {
            replay().map_err(IoError::other)?;
        }
        _ => divan::main(),
    }
    Ok(())
}

#[path = "../tests/support/trees/factory.rs"]
mod fixture_trees;

/// Select both worker services outside the observed operation.
fn bindings<I>(kit: I) -> (I, impl Dictionaries<Instruments = I>, impl FileTrees)
where
    I: Instruments,
{
    let trees = fixture_trees::new(kit.clone());
    let (kit, words) = symbols(kit);
    (kit, words, trees)
}

#[path = "../tests/support/terms/factory.rs"]
mod fixture_terms;

#[path = "../tests/support/author/fake.rs"]
mod author_fixture;

#[path = "../tests/support/connection/factory.rs"]
mod connection_factory;

#[path = "../tests/support/author/recorder.rs"]
mod author_replay;

#[path = "../tests/support/symbols/factory.rs"]
mod fixture_symbols;

#[path = "../tests/support/inputs/factory.rs"]
pub(crate) mod fixture_inputs;

/// Apply the selected policy over the captured name, using the provider's declared manifests.
fn classify<F>(classifier: &F, path: &str) -> PrimaryFileRole
where
    F: FilesServicePort,
{
    classifier.primary_role_from_manifests(
        SourcePath::from(path),
        linked_fake::MANIFEST_NAMES.iter().copied(),
    )
}

impl<const PROJECT: bool> BindingReplay<PROJECT> {
    /// Bind the manifest reader as a private constructor before requesting a worker.
    pub(crate) fn bound_roles<D, P, WFn, F, C, W>(service: D, path: &str) -> [PrimaryFileRole; 2]
    where
        D: ProjectServicePort<ComponentKit, P, WFn, Project = P, Worker = WFn>,
        P: Fn() -> ProjectDependencies<F, C>,
        WFn: Fn(ComponentKit) -> W + Send + Sync + 'static,
        F: FilesServicePort,
        W: FilesServicePort + 'static,
    {
        let project = service.project();
        let selection = service.into_worker();
        let bound = ryo_language::walk::concepts::bound_walk::factory::new(
            selection.instruments,
            selection.worker,
            classify::<W>,
        );
        let worker = bound.parts();
        [
            classify(&project.files, path),
            (worker.constructors)(&worker.roles, path),
        ]
    }
}
impl WalkRequestsKeyReplay {
    /// Select a typed key ordinal for the captured provider declaration.
    pub(crate) fn measure_key(kit: &ComponentKit, declared: &[Column], requested: Column) -> Count {
        ryo_language::walk::factory::new(kit.clone()).key_ordinal(declared, requested)
    }
}

#[path = "../tests/support/numbering/factory.rs"]
mod numbering;

#[path = "../tests/support/visit/factory.rs"]
mod visit_fixture;

impl ParseMemoryReplay {
    /// This replay provider accepts every path, has no per-file project, and does not render.
    pub(crate) fn check_contracts<W, P>(
        linked: &LanguageConnection<W, P>,
        bytes: &[u8],
    ) -> Result<(), ReplayError>
    where
        W: WalkEngineServicePort,
        P: LinkedServicePort,
    {
        let mut service = memory_factory::new(Off, linked, |_| HeapBytes::default());
        let path = SourcePath::from("contract.fixture");
        let source = ByteSlice::from(bytes);
        let naming = service.check_naming_routing(path, SourcePath::from("foreign.data"), source);
        if naming != Err(NamingContractError::UnrecognizedPathAccepted) {
            return Err(ReplayError::new(format!("unexpected routing {naming:?}")));
        }
        service
            .check_project_wanted_gate(BrokenManifestProbe::None, PerFileSupport::Unsupported)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        service
            .check_render_capability(path, source, RenderSupport::Unsupported)
            .map_err(|error| ReplayError::new(error.to_string()))
    }

    /// Measure one prepared sample through the production walk service.
    pub(crate) fn measure<W, P>(
        (linked, source, ceiling, peaks, kit): &mut (
            LanguageConnection<W, P>,
            Vec<u8>,
            ParseMemoryMultiplier,
            [usize; 2],
            ComponentKit,
        ),
    ) -> (Result<ParseMemoryReport, ParseMemoryError>, usize)
    where
        W: WalkEngineServicePort,
        P: LinkedServicePort,
    {
        let mut calls = 0_usize;
        let result = memory_factory::new(kit.clone(), linked, |_| {
            let bytes = peaks.get(calls).copied().unwrap_or(usize::MAX);
            calls += 1;
            HeapBytes::from(bytes)
        })
        .check_multiplier(ParseMemorySample {
            path: SourcePath::from("contract.fixture"),
            source: ByteSlice::from(source.as_slice()),
            max_multiplier: *ceiling,
        });
        (result, calls)
    }
}

impl ScratchReplay {
    /// Measure one prepared sample through the production walk service.
    pub(crate) fn measure<W, P>(
        (linked, large, tiny, limit, live, kit): &mut ScratchInput<W, P>,
    ) -> (Result<ScratchShrinkReport, ScratchShrinkError>, usize)
    where
        W: WalkEngineServicePort,
        P: LinkedServicePort,
    {
        let mut calls = 0_usize;
        let result = memory_factory::new(kit.clone(), linked, |_| {
            let bytes = live.get(calls).copied().unwrap_or(usize::MAX);
            calls += 1;
            HeapBytes::from(bytes)
        })
        .check_scratch_high_water_shrink(ScratchShrinkSample {
            path: SourcePath::from("contract.fixture"),
            large_source: ByteSlice::from(large.as_slice()),
            tiny_source: ByteSlice::from(tiny.as_slice()),
            max_retained_bytes: *limit,
        });
        (result, calls)
    }
}

/// Compose a measured registration for each heap trace.
fn memory_language(kit: ComponentKit, walk: BatchWalkFactory<ComponentKit>) -> Result<LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>, FixedNamesError> {
    let (recorder, description) = (kit.clone(), numbering::description(kit));
    let cells = ryo_relations::cells::factory::new(recorder.clone());
    ryo_language::link!("bench-lang", walk: walk.with_cells(cells.clone()), project: connection_fake::ConnProject, dictionaries: fixture_symbols::new(recorder.clone()), cells: cells.clone(), catalog: fixture_terms::catalog(recorder.clone()), description: description, instruments: recorder.clone(), register: &mut ryo_language::walk::concepts::registrar::factory::new(ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), recorder.clone()), fixture_trees::new(recorder.clone()), recorder.clone()),)
}
