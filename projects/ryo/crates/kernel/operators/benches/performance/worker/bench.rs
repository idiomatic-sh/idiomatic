//! Validate and exercise the public fill, frame and table lifecycle together.
use crate::suites::checked;
use crate::tables::Store;
use ryo_operators::run::interface::{
    WorkerFactory as _, WorkerFills as _, WorkerFrame as _, WorkerResults as _, WorkerTables as _,
};
use ryo_operators::run::service::WorkerStores;
use ryo_operators::{FileBuffers, FrameColoring, NodeTable};
use ryo_table::table::service::{reserved_words, word_map};
use ryo_table::{
    AnswerLocation, AnswerWrite, CellKind, CellWord, PopulationEquality, Shape, ShapeColumn,
    StoredRead as _, TableFill, TableWrite, WordRenumbering, WorkerShare,
};

/// Run one request including a provider fill and a carried population.
fn request(worker: &mut FileBuffers<Store<false>>) -> Result<[u64; 11], ryo_table::TableError> {
    let shape = |names: &[(&str, CellKind)]| {
        Shape::from(
            names
                .iter()
                .map(|&(name, kind)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind,
                })
                .collect::<Vec<_>>(),
        )
    };
    worker.set_coloring(FrameColoring::Identity);
    let symbols = worker.prepare(&shape(&[("symbol", CellKind::Symbol)]));
    let mut fill = worker.write_filled(&symbols);
    TableFill::column(&mut fill, vec![1.into(), 0.into()]);
    let slot = worker.filled(fill)?;
    let raw = worker.raw(&slot).cell(0.into(), 0.into());
    worker.bind_words(&slot, || {
        word_map(
            WordRenumbering(&[47.into(), 31.into()]),
            reserved_words(CellWord::from(99)),
        )
    });
    let mapped = worker.bound(&slot);
    let population = worker.population(&symbols, &[&mapped, &mapped])?;
    let different = worker.same_rows(&population, &mapped) == PopulationEquality::Different;
    let id = 0.into();
    worker.seed(id, population);
    worker.protect(&[id]);
    worker.release_frame_nodes(&[id]);
    worker.clear_file_memo();
    let carried = worker.with_restricted_frame(|frame| {
        let NodeTable::Materialized(table) = frame.table(id) else {
            return 0;
        };
        u64::from(frame.read(&table).cell(3.into(), 0.into()))
    });
    let ranked = worker.prepare(&shape(&[
        ("symbol", CellKind::Symbol),
        ("rank", CellKind::Number),
    ]));
    let reader = worker.read(&mapped);
    let mut prefix = worker.write_prefix(&ranked, &reader);
    prefix.append(&reader);
    TableWrite::column(&mut prefix, vec![11.into(), 13.into()]);
    let extended = TableWrite::finish(prefix);
    let ranked_rows = worker.read(&extended);
    let first = ranked_rows.cell(0.into(), 0.into());
    let rank = ranked_rows.cell(0.into(), 1.into());
    let second = ranked_rows.cell(1.into(), 0.into());
    let next_rank = ranked_rows.cell(1.into(), 1.into());
    let answers = worker.prepare(&shape(&[
        ("rule", CellKind::Number),
        ("line", CellKind::Number),
        ("column", CellKind::Number),
    ]));
    let mut writer = worker.write_answers(&answers, 1.into());
    writer.answer(
        vec![19.into()].into_boxed_slice(),
        AnswerLocation {
            line: 21.into(),
            column: 23.into(),
        },
    );
    let answer = AnswerWrite::finish(writer);
    let response = worker.read(&answer);
    let rule = response.cell(0.into(), 0.into());
    let line = response.cell(0.into(), 1.into());
    let column = response.cell(0.into(), 2.into());
    for table in [mapped, extended, answer] {
        worker.release(table);
    }
    worker.ended();
    worker.request_ended();
    let fresh =
        matches!(worker.table(id), NodeTable::Absent) && u64::from(worker.counts().step_runs) == 0;
    Ok([
        raw.into(),
        u64::from(different),
        carried,
        first.into(),
        rank.into(),
        second.into(),
        next_rank.into(),
        rule.into(),
        line.into(),
        column.into(),
        u64::from(fresh),
    ])
}

/// Check independent raw, mapped, retained and packed answers across reuse.
pub(crate) fn verify() {
    let mut worker = WorkerStores::new(Store::<false>::default(), instrumentation::Off)
        .open(WorkerShare(1.into()));
    for turn in 0_u32..2 {
        assert_eq!(
            checked(request(&mut worker), "worker request"),
            [1, 1, 47, 31, 11, 47, 13, 19, 21, 23, 1],
            "unexpected worker output on request {turn}"
        );
    }
}

/// Reuse the selected worker for N complete small requests.
pub(crate) fn worker_lifecycle(bencher: divan::Bencher<'_, '_>, size: u32) {
    let mut worker = WorkerStores::new(Store::<false>::default(), instrumentation::Off)
        .open(WorkerShare(1.into()));
    bencher.bench_local(|| {
        crate::suites::repeat(size, || checked(request(&mut worker), "worker request"));
    });
}
