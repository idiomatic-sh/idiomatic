//! Register store replays across the four-corpus matrix and Divan growth workloads.
use builder::TablesExpected;
use builder::{AnswerReader, AnswerRows, AnswerWriter};
use divan::{Bencher, Divan};
use instrumentation::Off;
use ryo_replay::{ReplayError, Suite, benches as paired};
use ryo_store::tables::concepts::answer_rows::interface::AnswerRowsServicePort;
use ryo_store::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use ryo_store::tables::concepts::packed_population::interface::PackedPopulationServicePort as _;
use ryo_store::tables::concepts::packed_table::interface::PackedTableServicePort as _;
use ryo_store::tables::concepts::packed_table::types::PackedTable;
use ryo_store::tables::concepts::packed_words::interface::PackedWordsServicePort as _;
use ryo_store::tables::concepts::packed_words::types::Words;
use ryo_store::tables::concepts::prepared_shape::interface::PreparedShapeServicePort;
use ryo_store::tables::concepts::worker_column::interface::WorkerColumnServicePort as _;
use ryo_store::tables::concepts::worker_column::types::{ColumnCache, WordTranslation};
use ryo_store::tables::concepts::worker_reader::interface::WorkerReaderServicePort;
use ryo_store::tables::concepts::worker_room::interface::WorkerRoomServicePort as _;
use ryo_store::tables::concepts::worker_room::types::WorkerRoom;
use ryo_store::tables::concepts::worker_table::interface::WorkerTableServicePort;
use ryo_store::tables::concepts::{
    answer_reader, answer_rows, answer_writer, kept_indexes, packed_population, packed_reader,
    packed_table, packed_words, prepared_shape, worker_column, worker_reader, worker_room,
    worker_table,
};
use ryo_table::answer_write::interface::AnswerWriteServicePort as _;
use ryo_table::column_pool::interface::ColumnPoolServicePort as _;
use ryo_table::column_pool::types::PoolColumns;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::pack_tables::interface::PackTablesServicePort as _;
use ryo_table::row_lookup::types::{IndexKey, IndexSpare};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{AnswerLocation, CellKind, RowNumber};
use ryo_table::table::types::{CellWord, Count, PackedColumn, RowCount};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::io::{Error, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::{hint, io};
use suites::tables::{
    AnswersReplay, AssembleReplay, DistinctReplay, EncoderReplay, FinishReplay, KeptIndexReplay,
    MatchReplay, MaterializeReplay, OwnedReplay, PackReplay, PackedOpenReplay, PostingsReplay,
    PrepareReplay, ReceiveReplay, ShortPackReplay, TablesReplay, TranslateReplay, WorkerReplay,
};
#[path = "../tests/support/store/builder.rs"]
mod graph;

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
    suite.run_corpus_matrix_with::<TablesReplay, _>(&subject_dir, |kit| {
        (builder::stores(kit), check_components)
    })?;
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

/// Compare an encoding to independent capture keys without using the production decoder.
fn check_encoding(words: &Words, keys: &[CellWord]) -> Result<(), ReplayError> {
    let matches = match words {
        Words::Constant(value) => keys.iter().all(|key| key == value),
        Words::Sequence(base) => keys.iter().enumerate().all(|(row, key)| {
            u64::try_from(row)
                .ok()
                .and_then(|offset| u64::from(*base).checked_add(offset))
                == Some(u64::from(*key))
        }),
        Words::Byte(base, deltas) => {
            deltas.len() == keys.len()
                && keys.iter().zip(deltas.iter()).all(|(key, delta)| {
                    u64::from(*base).checked_add(u64::from(delta.0)) == Some(u64::from(*key))
                })
        }
        Words::Short(base, deltas) => {
            deltas.len() == keys.len()
                && keys.iter().zip(deltas.iter()).all(|(key, delta)| {
                    u64::from(*base).checked_add(u64::from(delta.0)) == Some(u64::from(*key))
                })
        }
        Words::Int(base, deltas) => {
            deltas.len() == keys.len()
                && keys.iter().zip(deltas.iter()).all(|(key, delta)| {
                    u64::from(*base).checked_add(u64::from(delta.0)) == Some(u64::from(*key))
                })
        }
        Words::Full(values) => values.as_ref() == keys,
        _ => false,
    };
    if matches {
        Ok(())
    } else {
        Err(ReplayError::new("encoded words differ from captured keys"))
    }
}

/// Cross-check the direct component paths on the same capture in a separate, unmeasured room.
fn check_components(
    shape: &Shape,
    keys: &[CellWord],
    probes: &[CellWord],
    expected: &TablesExpected,
) -> Result<(), ReplayError> {
    let rooms = Rc::new(worker_room::factory::new(
        Rc::new(WorkerRoom::default()),
        Off,
    ));
    let indexes = Rc::new(kept_indexes::factory::new(
        ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
        Off,
    ));
    let population = packed_population::factory::new(Rc::clone(&rooms), Rc::clone(&indexes), Off);
    let receiver = packed_table::factory::new(
        Rc::clone(&rooms),
        |packed| packed_reader::factory::new(packed, &Off),
        Off,
    );
    let tables = Rc::new(worker_table::factory::new(
        pool::new(Off),
        Off,
        rooms,
        indexes,
        worker_column::factory::new(Off),
        population,
    ));
    let readers = worker_reader::factory::new(Off);
    let answers = answer_rows::factory::new(
        |decl, capacity| {
            answer_writer::factory::new(
                decl,
                capacity,
                |schema, rows| answer_reader::factory::new(schema, rows, &Off),
                &Off,
            )
        },
        Off,
    );
    let mut batch = AnswerRowsServicePort::open(&answers, shape, expected.rows);
    for (line, &key) in (1_u32..).zip(keys) {
        batch.answer(
            Box::new([1_u64.into(), key]),
            AnswerLocation {
                line: line.into(),
                column: 2_u32.into(),
            },
        );
    }
    let published = batch.finish();
    let prepared = PreparedShapeServicePort::open(&prepared_shape::factory::new(Off), shape);
    let factory = graph::stores(pool::new(Off), Off);
    let mut store = factory.worker(WorkerShare(1.into()));
    let mut writer = store.write(&prepared, expected.rows);
    for &key in keys {
        writer.row(&[1_u64.into(), key]);
    }
    let packed = store
        .pack(
            &writer.finish(),
            1_u64.into(),
            [PackedColumn::Constant(1_u64.into()), PackedColumn::Original],
        )
        .map_err(|err| ReplayError::new(err.to_string()))?;
    let inspected = receiver.inspect(&packed);
    let encoder = packed_words::factory::new(Off);
    let payload = encoder.encode(keys);
    check_encoding(&payload, keys)?;
    let observed: Vec<_> = (0_u32..)
        .zip(keys)
        .map(|(row, _)| inspected.cell(row.into(), 1.into()))
        .collect();
    let published_keys: Vec<_> = (0_u32..)
        .zip(keys)
        .map(|(row, _)| published.cell(row.into(), 1.into()))
        .collect();
    if published_keys != keys
        || observed != keys
        || published.rows() != expected.rows
        || inspected.rows() != expected.rows
    {
        return Err(ReplayError::new(
            "packed keys or answer count differ from capture",
        ));
    }
    check_storage(&tables, &readers, shape, keys, &packed)?;
    check_postings(tables.indexes(), keys, probes, expected)
}

/// Compare ordered per-column postings with all captured replies.
fn check_postings(
    indexes: &impl KeptIndexesServicePort,
    keys: &[CellWord],
    probes: &[CellWord],
    expected: &TablesExpected,
) -> Result<(), ReplayError> {
    let mut kept = indexes.new_kept(1.into());
    let index = indexes
        .get_or_build(
            &kept,
            0.into(),
            keys.iter().map(|&word| IndexKey::from(u64::from(word))),
        )
        .map_err(|column| ReplayError::new(format!("missing key column {column:?}")))?;
    for (&probe, rows) in probes.iter().zip(&expected.replies) {
        let matched = indexes.rows_for(index, probe);
        if matched.0 != rows {
            return Err(ReplayError::new(
                "direct postings differ from captured replies",
            ));
        }
    }
    indexes.recycle(&mut kept);
    Ok(())
}

/// Verify owned, retained, lent and packed storage against the captured column.
fn check_storage<C>(
    tables: &Rc<C>,
    readers: &impl WorkerReaderServicePort<C, Table = C::Table>,
    shape: &Shape,
    keys: &[CellWord],
    packed: &PackedTable,
) -> Result<(), ReplayError>
where
    C: WorkerTableServicePort,
{
    let rooms = tables.rooms();
    let block = rooms.piece_block(packed);
    let other = rooms.piece_block(packed);
    if !Rc::ptr_eq(&block, &other) {
        return Err(ReplayError::new("piece cache did not share a packed block"));
    }
    let first = std::ptr::from_ref(&*rooms.borrow_distinct());
    let second = std::ptr::from_ref(&*rooms.borrow_distinct());
    if first != second {
        return Err(ReplayError::new("worker did not reuse distinct scratch"));
    }
    let population = tables
        .population()
        .assemble(shape, &[packed])
        .map_err(|err| ReplayError::new(err.to_string()))?;
    let full = tables.population().materialize(&population);
    let again = tables.population().materialize(&population);
    if !std::ptr::eq(full, again) {
        return Err(ReplayError::new("materialized population changed on reuse"));
    }
    let shared = tables.wrap_population(population);
    let rows = RowCount::from(keys.len());
    let owned = tables.wrap_owned(
        shape.clone(),
        rows,
        vec![vec![1_u64.into(); keys.len()], keys.to_vec()],
    );
    let mut columns = PoolColumns(Vec::new());
    let charge = tables.pool().take_retained(rows, 2.into(), &mut columns);
    for (column, data) in columns
        .0
        .iter_mut()
        .zip([vec![1_u64.into(); keys.len()], keys.to_vec()])
    {
        column.extend(data);
    }
    let retained = tables.wrap_owned_with_retained(shape.clone(), rows, columns.0, charge);
    let cache = ColumnCache::from(Count::from(1));
    let cursor = tables.columns().lent_column(
        &cache,
        0.into(),
        keys,
        CellKind::Number,
        WordTranslation::Original,
    );
    for table in [&owned, &retained, &shared] {
        let reader = WorkerReaderServicePort::open(readers, table);
        if reader.rows() != rows {
            return Err(ReplayError::new("wrapped row count differs from capture"));
        }
        for (row, &key) in (0_u32..).map(RowNumber::from).zip(keys) {
            let cell = tables.columns().lent_cell(
                &cache,
                0.into(),
                row,
                keys,
                CellKind::Number,
                WordTranslation::Original,
            );
            if cell != key || cursor.at(row) != key || reader.cell(row, 1.into()) != key {
                return Err(ReplayError::new("storage path changed a captured key"));
            }
        }
    }
    Ok(())
}
