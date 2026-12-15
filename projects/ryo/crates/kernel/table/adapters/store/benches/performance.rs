//! Register store replays across the four-corpus matrix and Divan growth workloads.
use builder::{AnswerReader, AnswerRows, AnswerWriter};
use divan::{Bencher, Divan};
use instrumentation::Off;
use ryo_replay::{ReplayError, Suite, benches as paired};
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{CellWord, Count, PackedColumn, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::io::{Error, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::{hint, io};
use suites::tables::{
    AnswersReplay, AssembleReplay, DistinctReplay, EncoderReplay, FinishReplay, KeptIndexReplay,
    MatchReplay, MaterializeReplay, OwnedReplay, PackReplay, PackedOpenReplay, PostingsReplay,
    PrepareReplay, ReceiveReplay, ShortPackReplay, TablesReplay, TranslateReplay, WorkerReplay,
};

#[path = "../tests/support/tables/builder.rs"]
mod builder;
/// Replay cases and growth workloads for `tables`.
mod suites;

#[path = "../tests/support/columns/fake.rs"]
mod pool;

/// The measurement operations present in a complete growth run.
const OPERATIONS: [&str; 2] = ["tables/write_and_release", "tables/read_keep_and_finish"];

/// Base size for synthetic growth arms (`SIZE` and `4 * SIZE`); `64` matches `tests.tsv:31`.
const SIZE: u32 = 64;

/// Replay the store service across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tables");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix_with::<KeptIndexReplay, _>(&subject_dir, builder::stores)?;
    suite.run_corpus_matrix_with::<TablesReplay, _>(&subject_dir, builder::stores)?;
    suite.run_corpus_matrix_with::<PackReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.tables.pack"))
    })?;
    suite.run_corpus_matrix_with::<ShortPackReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.tables.pack"))
    })?;
    suite.run_corpus_matrix_with::<WorkerReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.factory.worker"))
    })?;
    suite.run_corpus_matrix_with::<FinishReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.writer.finish"))
    })?;
    suite.run_corpus_matrix_with::<AssembleReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.tables.population"))
    })?;
    suite.run_corpus_matrix_with::<MaterializeReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.population.full"))
    })?;
    suite.run_corpus_matrix_with::<PostingsReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.population.postings"))
    })?;
    suite.run_corpus_matrix_with::<DistinctReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.tables.distinct"))
    })?;
    suite.run_corpus_matrix_with::<TranslateReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.reader.translate"))
    })?;
    suite.run_corpus_matrix_with::<PrepareReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.tables.prepare"))
    })?;
    suite.run_corpus_matrix_with::<AnswersReplay<AnswerRows>, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.tables.answers"))
    })?;
    suite.run_corpus_matrix_with::<AnswersReplay<AnswerReader>, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.answer_reader.open"))
    })?;
    suite.run_corpus_matrix_with::<AnswersReplay<AnswerWriter>, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.answer_writer.open"))
    })?;
    suite.run_corpus_matrix_with::<ReceiveReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.tables.renumber"))
    })?;
    suite.run_corpus_matrix_with::<OwnedReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.table.owned"))
    })?;
    suite.run_corpus_matrix_with::<EncoderReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.pack.slice"))
    })?;
    suite.run_corpus_matrix_with::<MatchReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.reader.matching"))
    })?;
    suite.run_corpus_matrix_with::<PackedOpenReplay, _>(&subject_dir, |kit| {
        builder::stores(kit.at_point("store.packed.open"))
    })?;
    suite.finish()
}

/// Number of parallel worker threads in `read_keep_and_finish` (`tests.tsv:31`).
const BENCH_WORKERS: usize = 2;
/// Number of files processed per worker in `read_keep_and_finish` (`tests.tsv:31`).
const BENCH_FILES: usize = 50;

/// Prescribed Divan benchmark (`tests.tsv:31`): two workers x 50 files x `words` words each.
/// Retains, packs, assembles, and consumes the joined bucket length inside the timed closure.
#[divan::bench(name = "tables/read_keep_and_finish", args = [SIZE, 4 * SIZE])]
fn bench_read_keep_and_finish(bencher: Bencher<'_, '_>, words: u32) {
    let stores = builder::stores(Off);
    let shape = builder::file_word_shape();
    let word_count = usize::try_from(words).unwrap_or(usize::MAX);
    bencher.bench_local(|| {
        let mut packed_all = Vec::with_capacity(BENCH_WORKERS * BENCH_FILES);
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(BENCH_WORKERS);
            for worker_id in 0..BENCH_WORKERS {
                let factory = stores.clone();
                let worker_shape = shape.clone();
                handles.push(scope.spawn(move || {
                    let mut store = factory.worker(WorkerShare(Count::from(BENCH_WORKERS)));
                    let step = store.prepare(&worker_shape);
                    let mut local = Vec::with_capacity(BENCH_FILES);
                    for file_idx in 0..BENCH_FILES {
                        let home = u64::try_from(worker_id * BENCH_FILES + file_idx + 1)
                            .unwrap_or(u64::MAX);
                        let mut writer = store.write_retained(&step, RowCount::from(word_count));
                        for word_idx in 0..word_count {
                            let value = home
                                .wrapping_mul(1024)
                                .wrapping_add(u64::try_from(word_idx).unwrap_or(u64::MAX));
                            writer.row(&[CellWord::from(home), CellWord::from(value)]);
                        }
                        let table = writer.finish();
                        if let Ok(packed) = store.pack(
                            &table,
                            CellWord::from(home),
                            [
                                PackedColumn::Constant(CellWord::from(home)),
                                PackedColumn::Original,
                            ],
                        ) {
                            local.push(packed);
                        }
                        store.release(table);
                    }
                    local
                }));
            }
            for handle in handles {
                if let Ok(mut batch) = handle.join() {
                    packed_all.append(&mut batch);
                }
            }
        });
        let mut coordinator = stores.worker(WorkerShare(Count::from(1)));
        let step = coordinator.prepare(&shape);
        let refs: Vec<_> = packed_all.iter().collect();
        if let Ok(population) = coordinator.population(&step, &refs) {
            let joined_rows = coordinator.read(&population).rows();
            let _observed = hint::black_box(joined_rows);
            coordinator.release(population);
        }
    });
}

/// Growth benchmark timing steady pooled `write` + `finish` + `release` at `count` rows.
#[divan::bench(name = "tables/write_and_release", args = [SIZE, 4 * SIZE])]
fn bench_write_and_release(bencher: Bencher<'_, '_>, count: u32) {
    let stores = builder::stores(Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = builder::file_word_shape();
    let step = store.prepare(&shape);
    let rows = usize::try_from(count).unwrap_or(usize::MAX);
    bencher.bench_local(|| {
        let mut writer = store.write(&step, RowCount::from(rows));
        for idx in 0..rows {
            let word = CellWord::from(u64::try_from(idx).unwrap_or(u64::MAX));
            writer.row(&[CellWord::from(1_u64), word]);
        }
        let table = writer.finish();
        let _observed = hint::black_box(store.read(&table).rows());
        store.release(table);
    });
}

/// Captures the standard Divan report without wrapping a second clock around measured work.
fn divan_report(program: &Path, samples: u32) -> IoResult<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(Error::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(Error::other)
}

/// Print both the Divan table and its per-element scaling costs.
fn measure(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(&OPERATIONS, &table, SIZE, &mut output)
}

/// Run the four-corpus replay matrix and paired Divan growth report by default.
fn main() -> IoResult<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            let samples = count.parse::<u32>().map_err(Error::other)?;
            Divan::default().sample_count(samples).run_benches();
        }
        [flag] if flag == "--stock-worker" => {
            paired::worker::run(
                &OPERATIONS,
                SIZE,
                env!("CARGO_CRATE_NAME"),
                io::stdin().lock(),
            )?;
        }
        [flag, reference] if flag == "--compare-growth" => {
            let program = std::env::current_exe()?.canonicalize()?;
            let reference = Path::new(reference).canonicalize()?;
            if reference == program {
                return Err(Error::other("choose a separate reference bench"));
            }
            writeln!(
                io::stdout().lock(),
                "package={} reference={} candidate={}",
                env!("CARGO_PKG_NAME"),
                reference.display(),
                program.display()
            )?;
            let receipt = paired::comparison::receipt_directory()?;
            writeln!(
                io::stdout(),
                "Native observation directory: {}",
                receipt.display()
            )?;
            paired::comparison::qualify(&OPERATIONS, SIZE, &reference, &program, &receipt)?;
        }
        [flag, ..] if flag == "--compare-growth" || flag.starts_with("--compare-growth=") => {
            return Err(Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(Error::other);
            let measurements = measure(3);
            cases.and(measurements)?;
        }
        _ if ryo_replay::selected_from_args(&args) => {
            replay().map_err(Error::other)?;
        }
        _ => divan::main(),
    }
    Ok(())
}
