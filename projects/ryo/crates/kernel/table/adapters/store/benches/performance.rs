//! Register store replays across the four-corpus matrix and Divan growth workloads.

#[path = "../tests/support/tables/builder.rs"]
mod builder;
/// Replay cases and growth workloads for `column_pool` and `tables`.
mod suites;
use builder::file_word_shape;
#[path = "../tests/support/worker/builder.rs"]
mod worker_builder;
use ryo_store::ColumnPoolService;
use ryo_table::{
    CellWord, Count, PackTables as _, PackedColumn, RowCount, StoreFactory as _, StoredRead as _,
    TableWrite as _, Tables as _, WorkerShare,
};
use std::hint::black_box;

use divan::Bencher;
use ryo_replay::benches as paired;
use ryo_replay::{ReplayError, Suite};
use std::io::{self, Write as _};
use std::process::{Command, Stdio};
use suites::{column_pool, tables};

/// The measurement operations present in a complete growth run.
const OPERATIONS: [&str; 3] = [
    "column_pool/round",
    "tables/write_and_release",
    "tables/read_keep_and_finish",
];

/// Base size for synthetic growth arms (`SIZE` and `4 * SIZE`); `64` matches `tests.tsv:31`.
const SIZE: u32 = 64;

/// Replay both store services across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tables");
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix::<column_pool::ColumnPoolReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<column_pool::RetainedPoolReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::KeptIndexReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::TablesReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::PackReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::ShortPackReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::WorkerReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::FinishReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::AssembleReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::MaterializeReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::PostingsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::DistinctReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::TranslateReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::PrepareReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::AnswersReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::ReceiveReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::OwnedReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::EncoderReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<tables::MatchReplay>(&subject_dir)?;
    suite.finish()
}

/// Time thread-local size-class column pool list/take/give reuse.
#[divan::bench(name = "column_pool/round", args = [SIZE, 4 * SIZE])]
fn bench_pool_round(bencher: Bencher<'_, '_>, count: u32) {
    column_pool::pool_round(bencher, count);
}

/// Number of parallel worker threads in `read_keep_and_finish` (`tests.tsv:31`).
const BENCH_WORKERS: usize = 2;
/// Number of files processed per worker in `read_keep_and_finish` (`tests.tsv:31`).
const BENCH_FILES: usize = 50;

/// Prescribed Divan benchmark (`tests.tsv:31`): two workers x 50 files x `words` words each.
/// Retains, packs, assembles, and consumes the joined bucket length inside the timed closure.
#[divan::bench(name = "tables/read_keep_and_finish", args = [SIZE, 4 * SIZE])]
fn bench_read_keep_and_finish(bencher: Bencher<'_, '_>, words: u32) {
    let stores = worker_builder::stores(
        ColumnPoolService::new(instrumentation::Off),
        instrumentation::Off,
    );
    let shape = file_word_shape();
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
            let _observed = black_box(joined_rows);
            coordinator.release(population);
        }
    });
}

/// Growth benchmark timing steady pooled `write` + `finish` + `release` at `count` rows.
#[divan::bench(name = "tables/write_and_release", args = [SIZE, 4 * SIZE])]
fn bench_write_and_release(bencher: Bencher<'_, '_>, count: u32) {
    let stores = worker_builder::stores(
        ColumnPoolService::new(instrumentation::Off),
        instrumentation::Off,
    );
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = file_word_shape();
    let step = store.prepare(&shape);
    let rows = usize::try_from(count).unwrap_or(usize::MAX);
    bencher.bench_local(|| {
        let mut writer = store.write(&step, RowCount::from(rows));
        for idx in 0..rows {
            let word = CellWord::from(u64::try_from(idx).unwrap_or(u64::MAX));
            writer.row(&[CellWord::from(1_u64), word]);
        }
        let table = writer.finish();
        let _observed = black_box(store.read(&table).rows());
        store.release(table);
    });
}

/// Captures the standard Divan report without wrapping a second clock around measured work.
fn divan_report(program: &std::path::Path, samples: u32) -> io::Result<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(io::Error::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(io::Error::other)
}

/// Print both the Divan table and its per-element scaling costs.
fn measure(samples: u32) -> io::Result<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(&OPERATIONS, &table, SIZE, &mut output)
}

/// Run the four-corpus replay matrix and paired Divan growth report by default.
fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            let samples = count.parse::<u32>().map_err(io::Error::other)?;
            divan::Divan::default().sample_count(samples).run_benches();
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
            let reference = std::path::Path::new(reference).canonicalize()?;
            if reference == program {
                return Err(io::Error::other("choose a separate reference bench"));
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
            return Err(io::Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            measure(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(io::Error::other);
            let measurements = measure(3);
            cases.and(measurements)?;
        }
        _ if ryo_replay::selected_from_args(&args) => {
            replay().map_err(io::Error::other)?;
        }
        _ => divan::main(),
    }
    Ok(())
}

/// Small arm for the buffer workloads, in columns or keys.
const BUFFER_SIZE: usize = 64;

/// Move a full batch of warmed buffers back and forth without touching the registry.
#[divan::bench(name = "column_pool/transfer", args = [BUFFER_SIZE, 4 * BUFFER_SIZE])]
fn bench_transfer(bencher: Bencher<'_, '_>, count: usize) {
    use ryo_store::column_pool::interface::{ColumnBatch as _, ColumnPool as _};
    let pool = ColumnPoolService::new(instrumentation::Off);
    let width = Count::from(count);
    let rows = RowCount::from(8);
    let mut donor = pool.list(width);
    let mut target = pool.list(width);
    pool.take(rows, width, &mut donor);
    bencher.bench_local(|| {
        target.take_from(&mut donor, rows, width);
        std::mem::swap(&mut target, &mut donor);
        black_box(donor.width())
    });
    pool.give(donor);
    pool.give(target);
}

/// Reuse nonempty provider buffers across repeated fills on one worker share.
#[divan::bench(name = "tables/recycle_fill", args = [BUFFER_SIZE, 4 * BUFFER_SIZE])]
fn bench_recycle_fill(bencher: Bencher<'_, '_>, count: usize) {
    use instrumentation::Off;
    use ryo_store::column_pool::interface::ColumnPool as _;
    use ryo_store::tables::concepts::kept_indexes::service::IndexService;
    use ryo_store::tables::concepts::population::service::PopulationService;
    use ryo_store::tables::concepts::worker_column::service::ColumnService;
    use ryo_store::tables::concepts::worker_room::{service::RoomService, types::WorkerRoom};
    use ryo_store::tables::concepts::worker_table::{
        interface::FillColumns as _, service::TableService,
    };
    use std::rc::Rc;
    let pool = ColumnPoolService::new(Off);
    let share = pool.share(WorkerShare(Count::from(1)));
    let room = Rc::new(WorkerRoom::default());
    let rooms = Rc::new(RoomService::new(Rc::clone(&room), Off));
    let indexes = Rc::new(IndexService::new(room, Off));
    let population = Rc::new(PopulationService::new(
        Rc::clone(&rooms),
        Rc::clone(&indexes),
        Off,
    ));
    let context = TableService::new(
        pool.for_share(&share),
        Off,
        rooms,
        indexes,
        ColumnService::new(Off),
        population,
    );
    let width = Count::from(count);
    bencher.bench_local(|| {
        let mut columns = context.take_fill_columns(width);
        for column in &mut columns {
            column.push(CellWord::from(1_u64));
        }
        context.return_fill_columns(black_box(columns));
    });
}

/// Measure a worker room's key-buffer checkout, fill and return cycle.
#[divan::bench(name = "tables/recycle_keys", args = [BUFFER_SIZE, 4 * BUFFER_SIZE])]
fn bench_recycle_keys(bencher: Bencher<'_, '_>, count: usize) {
    use ryo_store::tables::concepts::worker_room::{interface::KeyScratch as _, types::WorkerRoom};
    let room = WorkerRoom::default();
    let buffer = Vec::with_capacity(count);
    let original = buffer.as_ptr();
    room.return_key_scratch(buffer);
    let warmed = room.take_key_scratch();
    assert_eq!(
        warmed.as_ptr(),
        original,
        "the selected workload must reuse its key buffer"
    );
    room.return_key_scratch(warmed);
    bencher.bench_local(|| {
        let mut keys = room.take_key_scratch();
        keys.resize(count, CellWord::from(1_u64));
        room.return_key_scratch(black_box(keys));
    });
}
