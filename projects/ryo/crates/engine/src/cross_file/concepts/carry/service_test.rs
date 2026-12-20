//! Unit tests for `WorkerTransfer`, `CrossFileSinkServicePort` on `FileHandover`, and `CarryService`.
use super::interface::CarryServicePort;
use super::interface::JoinServicePort as _;
use super::types::IntakeState;
use super::types::SeedPrefix;
use crate::answers::types::AbsentWord;
use crate::cross_file::concepts::carry::types::{SeededHandover, TransferSeed};
use crate::cross_file::concepts::joined::interface::{
    JoinedFrontiersServicePort as _, JoinedServicePort,
};
use crate::cross_file::concepts::joined::types::{BlockKey, FrontierSlotKey, JoinedHandovers};
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::last_reader::types::ReaderTracker;
use crate::cross_file::types::{
    FinalizeState, Handover, Handovers, OwnedCutFrontier, TransferVocabulary,
};
use crate::scan::interface::CarryWriterServicePort as _;
use ryo_operators::run::interface::RunServicePort;
use std::sync::Arc;

use crate::scan::types::{BindingPlace, PartialRead, PartialRelation};
use crate::scan::types::{CarriedBlock, CarriedInput, CarrySource, CarryTable, CutFrontier};

use crate::scan::errors::{FileRefusal, PartialCause, ProjectRefusal};
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{FileLanguage, RequestPlace};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::partition::types::{Crossing, CrossingBound, Cut};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::{ReasonName, UnknownName, UnknownReason};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount, TextId, TextLookup};
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

type TestStore = Store;

fn carry_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("name".to_owned()),
            kind: CellKind::Symbol,
        },
    ])
}

struct WorkerFileInput<'a> {
    file_raw: u32,
    word: &'a [u8],
    notes: Option<&'a [u8]>,
    manifest: Option<&'a str>,
}

fn send_worker_file(
    buf: &mut impl RunServicePort<TestStore>,
    frozen: &FrozenDictionary,
    absent_id: TextId,
    paths: &[SourcePath<'_>],
    handover: &mut Handover<TestStore>,
    input: &WorkerFileInput<'_>,
) {
    let dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut dict = dict_service.layer(frozen);
    let reserved_id = dict_service.reserve(&mut dict, TextBytes::from(&b"unresolved"[..]));
    let sym = dict_service.intern(&mut dict, TextBytes::from(input.word));
    let prep = buf.writes().prepare(&carry_shape());
    let mut wr = buf.writes().write(&prep, RowCount::from(1_usize));
    wr.row(&[
        CellWord::from(u64::from(input.file_raw)),
        CellWord::from(u64::from(u32::from(sym))),
    ]);
    let table = wr.finish();

    let carry_svc = super::factory::new(
        Off,
        dict_service,
        crate::cross_file::concepts::packing::factory::new(Off),
    );
    let mut sink = carry_svc.file(handover);
    let retained = [ColumnNumber::from(0_u32), ColumnNumber::from(1_u32)];
    let reserved = [reserved_id];
    let source = CarrySource {
        paths,
        symbols: &dict,
        reserved: &reserved,
        absent: AbsentWord::Known(absent_id),
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    writer(&mut sink, buf.writes())
        .carry(
            source,
            FileId::from(input.file_raw),
            [CarryTable {
                block: CarriedBlock::from(0_u32),
                table: &table,
                retained: &retained,
            }],
        )
        .expect("carry succeeds");
    sink.frontier(
        FileId::from(input.file_raw),
        BindingPlace(Count::from(0_usize)),
        RequestPlace::from(0_u32),
        CutFrontier::Rows {
            inputs: &[CarriedInput::Block(CarriedBlock::from(0_u32))],
            partial: &[],
        },
    );
    if let Some(raw) = input.notes {
        sink.notes(
            FileId::from(input.file_raw),
            LanguageNumber::from(0_u32),
            Bytes::from(raw.to_vec()),
        );
    }
    if let Some(text) = input.manifest {
        sink.manifest(
            FileId::from(input.file_raw),
            ManifestText::from(text.to_owned()),
        );
    }
}

#[test]
fn file_handover_keeps_packed_rows_notes_manifest_and_joins_deterministically() {
    let factory = Store::default();
    let mut buf_a =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut buf_b =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let carry_svc = transfer(crate::cross_file::service_test::dictionaries(Off));

    let base_dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut base_dict = base_dict_service.layer(&FrozenDictionary::default());
    let absent_id = base_dict_service.reserve(&mut base_dict, TextBytes::from(&b""[..]));
    let frozen = base_dict_service.freeze(base_dict);
    let reason = UnknownName {
        reason: UnknownReason::from(1_u8),
        text: ReasonName::from("unresolved"),
    };
    let vocabs = [TransferVocabulary {
        language: LanguageNumber::from(0_u32),
        reasons: std::slice::from_ref(&reason),
    }];

    let paths = [SourcePath::from("a.txt"), SourcePath::from("b.txt")];
    let open_handover = || worker_handover(&frozen, absent_id, &vocabs);
    let mut h1 = open_handover();
    send_worker_file(
        &mut buf_a,
        &frozen,
        absent_id,
        &paths,
        &mut h1,
        &WorkerFileInput {
            file_raw: 1_u32,
            word: b"beta",
            notes: Some(&[1_u8, 2_u8]),
            manifest: None,
        },
    );
    carry_svc.finalize_handover(&mut h1);

    let mut h2 = open_handover();
    send_worker_file(
        &mut buf_b,
        &frozen,
        absent_id,
        &paths,
        &mut h2,
        &WorkerFileInput {
            file_raw: 0_u32,
            word: b"alpha",
            notes: None,
            manifest: Some("pkg = 1"),
        },
    );
    carry_svc.finalize_handover(&mut h2);

    // Join in reverse worker order; lexical path order ("a.txt" before "b.txt") still wins!
    let mut coord_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let joined = join(&carry_svc, &mut coord_store)
        .join_handovers(Handovers(vec![h1, h2]), SeedPrefix::Empty)
        .expect("join ok");
    assert_eq!(joined.paths.len(), 2_usize);
    assert_eq!(joined.paths[0].as_ref(), "a.txt");
    assert_eq!(joined.paths[1].as_ref(), "b.txt");

    let blk_a = joined
        .get_block(BlockKey {
            file: FileId::from(0_u32),
            block: CarriedBlock::from(0_u32),
        })
        .expect("blk_a present");
    let blk_b = joined
        .get_block(BlockKey {
            file: FileId::from(1_u32),
            block: CarriedBlock::from(0_u32),
        })
        .expect("blk_b present");
    let sym_a = TextId::from(
        u32::try_from(u64::from(
            blk_a.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32)),
        ))
        .unwrap_or(0),
    );
    let sym_b = TextId::from(
        u32::try_from(u64::from(
            blk_b.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32)),
        ))
        .unwrap_or(0),
    );
    assert_eq!(&joined.words[sym_a], b"alpha");
    assert_eq!(&joined.words[sym_b], b"beta");
    assert!(sym_a < sym_b);
    assert_eq!(
        joined.manifests.get(&FileId::from(0_u32)),
        Some(&ManifestText::from("pkg = 1".to_owned()))
    );
    assert!(joined.notes.contains_key(&FileId::from(1_u32)));
    assert!(matches!(
        joined
            .get_frontier(&FrontierSlotKey {
                file: FileId::from(0_u32),
                binding: BindingPlace(Count::from(0_usize)),
                request: RequestPlace::from(0_u32),
            })
            .as_deref(),
        Some(OwnedCutFrontier::Rows { .. })
    ));
}

#[test]
fn join_handovers_is_bit_for_bit_identical_when_worker_assignments_are_swapped() {
    let factory = Store::default();
    let carry_svc = transfer(crate::cross_file::service_test::dictionaries(Off));
    let base_dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut base_dict = base_dict_service.layer(&FrozenDictionary::default());
    let absent_id = base_dict_service.reserve(&mut base_dict, TextBytes::from(&b""[..]));
    let frozen = base_dict_service.freeze(base_dict);
    let paths = [
        SourcePath::from("a.rs"),
        SourcePath::from("b.rs"),
        SourcePath::from("common.rs"),
    ];

    let write_file = |handover: &mut Handover<TestStore>, file_raw: u32, words: &[&[u8]]| {
        let mut buf =
            crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
        let dict_service = crate::cross_file::service_test::dictionaries(Off);
        let mut dict = dict_service.layer(&frozen);
        let prep = buf.writes().prepare(&carry_shape());
        let mut wr = buf.writes().write(&prep, RowCount::from(words.len()));
        for (idx, word) in words.iter().enumerate() {
            let sym = dict_service.intern(&mut dict, TextBytes::from(*word));
            let target_file = if idx == 0_usize { 2_u32 } else { file_raw };
            wr.row(&[
                CellWord::from(u64::from(target_file)),
                CellWord::from(u64::from(u32::from(sym))),
            ]);
        }
        let table = wr.finish();
        let retained = [ColumnNumber::from(0_u32), ColumnNumber::from(1_u32)];
        let source = CarrySource {
            paths: &paths,
            symbols: &dict,
            reserved: &[],
            absent: AbsentWord::Known(absent_id),
            language: FileLanguage::Unclaimed,
        };
        let mut sink = carry_svc.file(handover);
        writer(&mut sink, buf.writes())
            .carry(
                source,
                FileId::from(file_raw),
                [CarryTable {
                    block: CarriedBlock::from(0_u32),
                    table: &table,
                    retained: &retained,
                }],
            )
            .expect("carry ok");
    };

    // Schedule 1: worker 0 gets a.rs then b.rs.
    let open_handover = || worker_handover(&frozen, absent_id, &[]);
    let mut s1_w0 = open_handover();
    write_file(&mut s1_w0, 0_u32, &[b"shared", b"zeta"]);
    write_file(&mut s1_w0, 1_u32, &[b"shared", b"alpha"]);
    carry_svc.finalize_handover(&mut s1_w0);

    // Schedule 2: worker 0 gets b.rs, worker 1 gets a.rs (swapped order and split workers).
    let mut s2_w0 = open_handover();
    write_file(&mut s2_w0, 1_u32, &[b"shared", b"alpha"]);
    carry_svc.finalize_handover(&mut s2_w0);
    let mut s2_w1 = open_handover();
    write_file(&mut s2_w1, 0_u32, &[b"shared", b"zeta"]);
    carry_svc.finalize_handover(&mut s2_w1);

    let mut coord = factory.worker(WorkerShare(Count::from(1_usize)));
    let j1 = join(&carry_svc, &mut coord)
        .join_handovers(Handovers(vec![s1_w0]), SeedPrefix::Empty)
        .expect("join 1");
    let j2 = join(&carry_svc, &mut coord)
        .join_handovers(Handovers(vec![s2_w0, s2_w1]), SeedPrefix::Empty)
        .expect("join 2");

    assert_eq!(j1.paths, j2.paths);
    assert_eq!(TextCount::from(&j1.words), TextCount::from(&j2.words));
    for slot in 0_u32..u32::try_from(u64::from(TextCount::from(&j1.words))).unwrap_or(0_u32) {
        let id = TextId::from(slot);
        assert_eq!(
            <&[u8]>::from(TextBytes::from(&j1.words[id])),
            <&[u8]>::from(TextBytes::from(&j2.words[id]))
        );
    }
    for file_raw in [0_u32, 1_u32] {
        let key = BlockKey {
            file: FileId::from(file_raw),
            block: CarriedBlock::from(0_u32),
        };
        let b1 = j1.get_block(key).expect("j1 block");
        let b2 = j2.get_block(key).expect("j2 block");
        for row in 0_u32..2_u32 {
            for col in 0_u32..2_u32 {
                assert_eq!(
                    b1.cell(RowNumber::from(row), ColumnNumber::from(col)),
                    b2.cell(RowNumber::from(row), ColumnNumber::from(col))
                );
            }
        }
    }
}

#[test]
fn missing_destination_absent_returns_missing_public_null() {
    let factory = Store::default();
    let mut buf =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let base_dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut base_dict = base_dict_service.layer(&FrozenDictionary::default());
    let src_absent = base_dict_service.reserve(&mut base_dict, TextBytes::from(&b""[..]));
    let frozen = base_dict_service.freeze(base_dict);

    let mut handover = handover(
        &frozen,
        AbsentWord::Missing,
        &[],
        &crate::cross_file::service_test::dictionaries(Off),
    );
    let dict = crate::cross_file::service_test::dictionaries(Off).layer(&frozen);
    let prep = buf.writes().prepare(&carry_shape());
    let mut wr = buf.writes().write(&prep, RowCount::from(1_usize));
    wr.row(&[
        CellWord::from(0_u64),
        CellWord::from(u64::from(u32::from(src_absent))),
    ]);
    let table = wr.finish();

    let paths = [SourcePath::from("only.txt")];
    let retained = [ColumnNumber::from(1_u32)];
    let source = CarrySource {
        paths: &paths,
        symbols: &dict,
        reserved: &[],
        absent: AbsentWord::Known(src_absent),
        language: FileLanguage::Unclaimed,
    };
    let carry_svc = super::factory::new(
        Off,
        base_dict_service,
        crate::cross_file::concepts::packing::factory::new(Off),
    );
    let mut sink = carry_svc.file(&mut handover);
    let res = writer(&mut sink, buf.writes()).carry(
        source,
        FileId::from(0_u32),
        [CarryTable {
            block: CarriedBlock::from(0_u32),
            table: &table,
            retained: &retained,
        }],
    );
    assert_eq!(res.err(), Some(TableError::MissingPublicNull));
}

fn assert_joined_equivalent(
    baseline: &JoinedHandovers<TestStore>,
    candidate: &JoinedHandovers<TestStore>,
    workers: usize,
) {
    assert_eq!(
        baseline.paths, candidate.paths,
        "paths match for {workers}w"
    );
    assert_eq!(
        TextCount::from(&baseline.words),
        TextCount::from(&candidate.words),
        "word count matches for {workers}w"
    );
    let word_count = u32::try_from(u64::from(TextCount::from(&baseline.words))).unwrap_or(0_u32);
    for slot in 0_u32..word_count {
        let id = TextId::from(slot);
        assert_eq!(
            <&[u8]>::from(TextBytes::from(&baseline.words[id])),
            <&[u8]>::from(TextBytes::from(&candidate.words[id])),
            "word slot {slot} matches for {workers}w"
        );
    }
    for file_raw in 0_u32..8_u32 {
        let key = BlockKey {
            file: FileId::from(file_raw),
            block: CarriedBlock::from(0_u32),
        };
        let b_base = baseline.get_block(key).expect("baseline block");
        let b_cand = candidate.get_block(key).expect("candidate block");
        for col in 0_u32..2_u32 {
            assert_eq!(
                b_base.cell(RowNumber::from(0_u32), ColumnNumber::from(col)),
                b_cand.cell(RowNumber::from(0_u32), ColumnNumber::from(col)),
                "cell ({file_raw}, {col}) matches for {workers}w"
            );
        }
        assert_eq!(
            baseline.manifests.get(&FileId::from(file_raw)),
            candidate.manifests.get(&FileId::from(file_raw)),
            "manifest matches for file {file_raw} on {workers}w"
        );
        assert_eq!(
            baseline.notes.contains_key(&FileId::from(file_raw)),
            candidate.notes.contains_key(&FileId::from(file_raw)),
            "notes presence matches for file {file_raw} on {workers}w"
        );
    }
}

#[test]
fn consuming_handover_join_is_identical_across_worker_counts_and_drops_transfer_maps() {
    let factory = Store::default();
    let carry_svc = transfer(crate::cross_file::service_test::dictionaries(Off));
    let base_dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut base_dict = base_dict_service.layer(&FrozenDictionary::default());
    let absent_id = base_dict_service.reserve(&mut base_dict, TextBytes::from(&b""[..]));
    let frozen = base_dict_service.freeze(base_dict);
    let reason = UnknownName {
        reason: UnknownReason::from(1_u8),
        text: ReasonName::from("unresolved"),
    };
    let vocabs = [TransferVocabulary {
        language: LanguageNumber::from(0_u32),
        reasons: std::slice::from_ref(&reason),
    }];
    let paths = [
        SourcePath::from("f0.rs"),
        SourcePath::from("f1.rs"),
        SourcePath::from("f2.rs"),
        SourcePath::from("f3.rs"),
        SourcePath::from("f4.rs"),
        SourcePath::from("f5.rs"),
        SourcePath::from("f6.rs"),
        SourcePath::from("f7.rs"),
    ];
    let payloads: [&[u8]; 8] = [
        b"omega", b"alpha", b"shared", b"delta", b"beta", b"shared", b"gamma", b"alpha",
    ];

    let build_joined = |worker_count: usize, reverse_workers: bool| {
        let mut workers: Vec<Handover<TestStore>> = std::iter::repeat_with(|| {
            handover(
                &frozen,
                AbsentWord::Known(absent_id),
                &vocabs,
                &crate::cross_file::service_test::dictionaries(Off),
            )
        })
        .take(worker_count)
        .collect();
        let mut buf =
            crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
        for (file_idx, &word) in payloads.iter().enumerate() {
            let worker_idx = file_idx % worker_count;
            let file_raw = u32::try_from(file_idx).expect("file_idx fits u32");
            send_worker_file(
                &mut buf,
                &frozen,
                absent_id,
                &paths,
                &mut workers[worker_idx],
                &WorkerFileInput {
                    file_raw,
                    word,
                    notes: (file_idx % 2 == 0).then_some(word),
                    manifest: (file_idx % 3 == 0).then_some("m = 1"),
                },
            );
        }
        for (idx, worker) in workers.iter_mut().enumerate() {
            if idx % 2 == 0 {
                carry_svc.finalize_handover(worker);
                assert_eq!(u64::from(TextCount::from(&worker.words)), 0_u64);
                assert!(worker.path_ids.is_empty());
                assert!(worker.reserved_reasons.is_empty());
                // Double finalization must be idempotent and preserve packed word buffers.
                carry_svc.finalize_handover(worker);
                assert_eq!(u64::from(TextCount::from(&worker.words)), 0_u64);
            }
        }
        if reverse_workers {
            workers.reverse();
        }
        let mut coord = factory.worker(WorkerShare(Count::from(1_usize)));
        join(&carry_svc, &mut coord)
            .join_handovers(Handovers(workers), SeedPrefix::Program(&frozen))
            .expect("consuming join succeeds")
    };

    let baseline = build_joined(1_usize, false);
    for (workers, reverse) in [(2_usize, false), (4_usize, true), (8_usize, true)] {
        let candidate = build_joined(workers, reverse);
        assert_joined_equivalent(&baseline, &candidate, workers);
    }
}

fn build_mixed_frontier_handover(b0: BindingPlace, req0: RequestPlace) -> Handover<TestStore> {
    let carry_svc = transfer(crate::cross_file::service_test::dictionaries(Off));

    let mut handover = handover(
        &FrozenDictionary::default(),
        AbsentWord::Missing,
        &[],
        &crate::cross_file::service_test::dictionaries(Off),
    );
    // File 0: partial-free empty frontier must be completely omitted (silent intake).
    {
        let mut sink = carry_svc.file(&mut handover);
        sink.frontier(
            FileId::from(0_u32),
            b0,
            req0,
            CutFrontier::Empty { partial: &[] },
        );
    }
    assert_eq!(
        handover.records.len(),
        0_usize,
        "partial-free Empty frontier must not allocate a FileHandoverRecord"
    );
    // File 1: Empty frontier WITH a PartialRead must be preserved for Unknown/Antijoin soundness.
    let partial_reads = [PartialRead {
        relation: PartialRelation::Named(RelationName::from("decl".to_owned())),
        cause: PartialCause::from("partial".to_owned()),
        lacking: Missing::Any,
    }];
    {
        let mut sink = carry_svc.file(&mut handover);
        sink.frontier(
            FileId::from(1_u32),
            b0,
            req0,
            CutFrontier::Empty {
                partial: &partial_reads,
            },
        );
    }
    // File 2: SyntaxRejected must be preserved.
    {
        let mut sink = carry_svc.file(&mut handover);
        sink.frontier(FileId::from(2_u32), b0, req0, CutFrontier::SyntaxRejected);
    }
    // File 3: Refused must be preserved.
    let refusal = FileRefusal::Project(ProjectRefusal::from("boom".to_owned()));
    {
        let mut sink = carry_svc.file(&mut handover);
        sink.frontier(
            FileId::from(3_u32),
            b0,
            req0,
            CutFrontier::Refused(&refusal),
        );
    }
    handover
}

#[test]
fn partial_free_empty_cut_frontiers_are_implicit_while_partials_rejected_and_refused_are_retained()
{
    check_retention(&crate::cross_file::concepts::joined::factory::new(
        Arc::new(crate::scan::service_test::catalog(Off)),
        crate::cross_file::service_test::dictionaries(Off),
        Off,
    ));
}
fn check_retention<J>(policy: &J)
where
    J: JoinedServicePort,
{
    let factory = Store::default();
    let carry_svc = transfer(crate::cross_file::service_test::dictionaries(Off));
    let b0 = BindingPlace(Count::from(0_usize));
    let req0 = RequestPlace::from(0_u32);
    let handover = build_mixed_frontier_handover(b0, req0);

    let mut coord = factory.worker(WorkerShare(Count::from(1_usize)));
    let mut joined = join(&carry_svc, &mut coord)
        .join_handovers(Handovers(vec![handover]), SeedPrefix::Empty)
        .expect("join succeeds");
    assert_eq!(usize::from(joined.live_frontier_count()), 3_usize);
    let slot_for = |file: u32| FrontierSlotKey {
        file: FileId::from(file),
        binding: b0,
        request: req0,
    };
    assert!(joined.get_frontier(&slot_for(0_u32)).is_none());
    assert!(matches!(
        joined.get_frontier(&slot_for(1_u32)).as_deref(),
        Some(OwnedCutFrontier::Empty { partial: kept }) if kept.len() == 1_usize
    ));
    assert!(matches!(
        joined.get_frontier(&slot_for(2_u32)).as_deref(),
        Some(OwnedCutFrontier::SyntaxRejected)
    ));
    assert!(matches!(
        joined.get_frontier(&slot_for(3_u32)).as_deref(),
        Some(OwnedCutFrontier::Refused(_))
    ));

    let cut = Cut {
        steps: Vec::new(),
        crossing: vec![Crossing {
            step: ryo_operators::steps::types::StepNumber::from(0_usize),
            columns: ryo_operators::prepare::types::ColumnSet(Box::new([ColumnNumber::from(
                0_u32,
            )])),
            keys: Vec::new(),
            bound: CrossingBound::All,
            subject: ryo_operators::prepare::types::SubjectScope::AllRows,
            shape: carry_shape(),
        }],
        emit: StepScope::CrossFile,
    };
    let last_reader = crate::cross_file::concepts::last_reader::factory::new(Off);
    let retention = open_retention(
        &last_reader,
        ReaderTracker::default(),
        std::mem::take(&mut joined.blocks),
        std::mem::take(&mut joined.frontiers),
    );
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let tables = J::Frontiers::<'_, TestStore, _, _>::from((policy, &mut buffers, &retention))
        .build_joined_frontiers(
            &cut,
            &[
                FileId::from(0_u32),
                FileId::from(1_u32),
                FileId::from(2_u32),
            ],
            b0,
            req0,
            &joined,
        )
        .expect(
            "implicit empty + partial empty + syntax rejected must build empty population cleanly",
        );
    let tbl = tables
        .0
        .get(&InputNumber::from(0_usize))
        .expect("crossing 0 table");
    assert_eq!(usize::from(buffers.as_ref().read(tbl).rows()), 0_usize);
    let err = J::Frontiers::<'_, TestStore, _, _>::from((policy, &mut buffers, &retention))
        .build_joined_frontiers(
            &cut,
            &[FileId::from(0_u32), FileId::from(3_u32)],
            b0,
            req0,
            &joined,
        )
        .expect_err("Refused frontier must still propagate as Err");
    assert_eq!(
        err,
        FileRefusal::Project(ProjectRefusal::from("boom".to_owned()))
    );
    let missing_err = J::Frontiers::<'_, TestStore, _, _>::from((policy, &mut buffers, &retention))
        .build_joined_frontiers(
            &cut,
            &[FileId::from(0_u32), FileId::from(99_u32)],
            b0,
            req0,
            &joined,
        )
        .expect_err("never-dispatched file must fail closed with missing file frontier");
    assert_eq!(
        missing_err,
        FileRefusal::Project(ProjectRefusal::from(
            crate::cross_file::constants::MSG_MISSING_FRONTIER.to_owned()
        ))
    );
}

fn worker_handover(
    frozen: &FrozenDictionary,
    absent_id: TextId,
    vocabulary: &[TransferVocabulary<'_>],
) -> Handover<TestStore> {
    handover(
        frozen,
        AbsentWord::Known(absent_id),
        vocabulary,
        &crate::cross_file::service_test::dictionaries(Off),
    )
}

#[test]
fn finalization_seals_the_file_intake_and_preserves_the_open_file() {
    let service = super::factory::new(
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        crate::cross_file::concepts::packing::factory::new(Off),
    );
    check(&service);
}
fn check<D>(service: &impl CarryServicePort<D>)
where
    D: InternServicePort,
{
    let mut worker = handover(
        &FrozenDictionary::default(),
        AbsentWord::Missing,
        &[],
        &crate::cross_file::service_test::dictionaries(Off),
    );
    let binding = BindingPlace(Count::from(0_usize));
    let request = RequestPlace::from(0_u32);
    let first = FileId::from(0_u32);
    assert_eq!(*service.file(&mut worker).as_ref(), IntakeState::Open);
    service
        .file(&mut worker)
        .frontier(first, binding, request, CutFrontier::SyntaxRejected);
    assert_eq!(Count::from(worker.records.len()), Count::from(1_usize));
    assert_eq!(worker.finalized, FinalizeState::Open);
    service.finalize_handover(&mut worker);
    assert_eq!(worker.finalized, FinalizeState::Finalized);
    assert_eq!(*service.file(&mut worker).as_ref(), IntakeState::Finalized);
    service.file(&mut worker).frontier(
        FileId::from(1_u32),
        binding,
        request,
        CutFrontier::SyntaxRejected,
    );
    assert_eq!(Count::from(worker.records.len()), Count::from(1_usize));
    let mut store = Store::default().worker(WorkerShare(Count::from(1_usize)));
    let joined = join(service, &mut store)
        .join_handovers(Handovers(vec![worker]), SeedPrefix::Empty)
        .expect("sealed worker");
    assert_eq!(joined.live_frontier_count(), Count::from(1_usize));
    assert!(matches!(
        joined
            .frontiers
            .get(&FrontierSlotKey {
                file: first,
                binding,
                request
            })
            .map(Arc::as_ref),
        Some(OwnedCutFrontier::SyntaxRejected)
    ));
}

fn open_retention<R>(
    service: &R,
    tracker: ReaderTracker,
    blocks: FxHashMap<BlockKey, Arc<<TestStore as PackTablesServicePort>::Packed>>,
    frontiers: FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>,
) -> R::Retention<'_, TestStore>
where
    R: LastReaderServicePort,
{
    R::Retention::from((service, tracker, blocks, frontiers))
}

pub(super) fn handover(
    prefix: &FrozenDictionary,
    absent: AbsentWord,
    vocab: &[TransferVocabulary<'_>],
    dict: &impl InternServicePort,
) -> Handover<TestStore> {
    SeededHandover::from((TransferSeed(prefix, absent), vocab, dict)).0
}
pub(super) fn writer<'a, W, S>(sink: &'a mut S, w: W) -> S::Writer<'a, W>
where
    W: WorkerWriteServicePort<Store = TestStore> + 'a,
    S: CrossFileSinkServicePort<TestStore, Off>,
{
    S::Writer::from((sink, w))
}
fn join<'a, D, C>(carry: &'a C, store: &'a mut Store) -> C::Join<'a, Store>
where
    D: InternServicePort,
    C: CarryServicePort<D>,
{
    C::Join::from((carry, store))
}

/// Bind both layers of a worker transfer to the same recorder.
fn transfer<D>(dictionaries: D) -> impl CarryServicePort<D>
where
    D: InternServicePort<Instruments = Off>,
{
    super::factory::new(
        Off,
        dictionaries,
        crate::cross_file::concepts::packing::factory::new(Off),
    )
}

#[test]
fn handover_keeps_nothing_of_a_silent_file() {
    let prefix = FrozenDictionary::default();
    let mut worker = handover(
        &prefix,
        AbsentWord::Missing,
        &[],
        &crate::cross_file::service_test::dictionaries(Off),
    );
    {
        let carry_svc = transfer(crate::cross_file::service_test::dictionaries(Off));
        let _silent = carry_svc.file(&mut worker);
    }
    assert_eq!(Count::from(worker.records.len()), Count::from(0_usize));
    assert_eq!(worker.paths.len(), 0_usize);
    assert_eq!(u64::from(TextCount::from(&worker.words)), 0_u64);
}

#[test]
fn transfer_vocabulary_reserves_distinct_ids_for_equal_spellings_across_languages() {
    let dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let _ordinary = dict_service.intern(&mut dict, TextBytes::from(&b"ambiguous"[..]));
    let frozen = dict_service.freeze(dict);

    let r0 = UnknownName {
        reason: UnknownReason::from(1_u8),
        text: ReasonName::from("ambiguous"),
    };
    let vocabs = [
        TransferVocabulary {
            language: LanguageNumber::from(0_u32),
            reasons: std::slice::from_ref(&r0),
        },
        TransferVocabulary {
            language: LanguageNumber::from(1_u32),
            reasons: std::slice::from_ref(&r0),
        },
    ];
    let worker = handover(
        &frozen,
        AbsentWord::Missing,
        &vocabs,
        &crate::cross_file::service_test::dictionaries(Off),
    );
    let lang0 = &worker.reserved_reasons[&LanguageNumber::from(0_u32)];
    let lang1 = &worker.reserved_reasons[&LanguageNumber::from(1_u32)];
    assert_ne!(lang0[0], lang1[0]);
    assert_eq!(
        dict_service.find(&worker.words, TextBytes::from(&b"ambiguous"[..])),
        TextLookup::Found(TextId::from(0_u32))
    );
}

#[test]
fn finalized_handover_refuses_carry_and_reserved_length_mismatch_returns_error() {
    let factory = Store::default();
    let mut buf =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let base_dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut base_dict = base_dict_service.layer(&FrozenDictionary::default());
    let absent_id = base_dict_service.reserve(&mut base_dict, TextBytes::from(&b""[..]));
    let frozen = base_dict_service.freeze(base_dict);
    let reason = UnknownName {
        reason: UnknownReason::from(1_u8),
        text: ReasonName::from("unresolved"),
    };
    let vocabs = [TransferVocabulary {
        language: LanguageNumber::from(0_u32),
        reasons: std::slice::from_ref(&reason),
    }];
    let shape = carry_shape();
    let prep = buf.writes().prepare(&shape);
    let mut wr = buf.writes().write(&prep, RowCount::from(1_usize));
    wr.row(&[CellWord::from(0_u64), CellWord::from(0_u64)]);
    let table = wr.finish();
    let paths = [SourcePath::from("only.txt")];
    let retained = [ColumnNumber::from(0_u32), ColumnNumber::from(1_u32)];
    let dict = crate::cross_file::service_test::dictionaries(Off).layer(&frozen);

    // Reserved-reason length mismatch is rejected instead of silently truncated.
    let mut h_mismatch = handover(
        &frozen,
        AbsentWord::Known(absent_id),
        &vocabs,
        &crate::cross_file::service_test::dictionaries(Off),
    );
    let bad_source = CarrySource {
        paths: &paths,
        symbols: &dict,
        reserved: &[],
        absent: AbsentWord::Known(absent_id),
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    let carry_svc = transfer(crate::cross_file::service_test::dictionaries(Off));
    let res = writer(&mut carry_svc.file(&mut h_mismatch), buf.writes()).carry(
        bad_source,
        FileId::from(0_u32),
        [CarryTable {
            block: CarriedBlock::from(0_u32),
            table: &table,
            retained: &retained,
        }],
    );
    assert!(matches!(res, Err(TableError::UnboundWord { .. })));

    // Calling file() after finalize refuses carry and commits nothing on drop.
    let mut h_final = handover(
        &frozen,
        AbsentWord::Known(absent_id),
        &[],
        &crate::cross_file::service_test::dictionaries(Off),
    );
    carry_svc.finalize_handover(&mut h_final);
    let ok_source = CarrySource {
        paths: &paths,
        symbols: &dict,
        reserved: &[],
        absent: AbsentWord::Known(absent_id),
        language: FileLanguage::Unclaimed,
    };
    {
        let mut sink = carry_svc.file(&mut h_final);
        let err = writer(&mut sink, buf.writes()).carry(
            ok_source,
            FileId::from(0_u32),
            [CarryTable {
                block: CarriedBlock::from(0_u32),
                table: &table,
                retained: &retained,
            }],
        );
        assert!(matches!(err, Err(TableError::UnboundFile { .. })));
    }
    assert_eq!(Count::from(h_final.records.len()), Count::from(0_usize));
}
