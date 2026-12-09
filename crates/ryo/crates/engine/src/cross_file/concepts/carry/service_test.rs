//! Unit tests for `CrossFileSink` on `FileHandover`, `finalize_handover`, and `join_handovers`.

use super::service::{finalize_handover, join_handovers};
use super::types::{Handover, TransferVocabulary};
use crate::cross_file::concepts::joined::types::{BlockKey, FrontierSlotKey, OwnedCutFrontier};
use crate::cross_file::types::Handovers;
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::types::{
    CarriedBlock, CarriedInput, CarrySource, CarryTable, CutFrontier,
};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::interface::CrossFileSink as _;
use crate::scan::types::{FileLanguage, RequestPlace};
use instrumentation::Off;
use ryo_language::{Bytes, LanguageNumber, ManifestText, SourcePath};
use ryo_relations::{FileId, ReasonName, UnknownName, UnknownReason};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::{FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, RowCount, RowNumber, Shape, ShapeColumn,
    StoreFactory as _, StoredRead as _, TableError, TableWrite as _, WorkerShare,
};

type TestStore = Store<ColumnPoolService<Off>, Off>;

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

#[expect(
    clippy::too_many_arguments,
    reason = "Test helper writes one file row, frontier, and optional notes/manifest into a handover."
)]
fn send_worker_file(
    buf: &mut ryo_operators::FileBuffers<TestStore>,
    frozen: &FrozenDictionary,
    absent_id: TextId,
    paths: &[SourcePath<'_>],
    handover: &mut Handover<TestStore>,
    file_raw: u32,
    word: &[u8],
    notes: Option<&[u8]>,
    manifest: Option<&str>,
) {
    let mut dict = ryo_symbols::intern::service::layer(frozen);
    let sym = dict.intern(TextBytes::from(word));
    let prep = ryo_operators::run::service::prepare(buf, &carry_shape());
    let mut wr = ryo_operators::run::service::write(buf, &prep, RowCount::from(1_usize));
    wr.row(&[
        CellWord::from(u64::from(file_raw)),
        CellWord::from(u64::from(u32::from(sym))),
    ]);
    let table = wr.finish();

    let mut sink = handover.file();
    let retained = [ColumnNumber::from(0_u32), ColumnNumber::from(1_u32)];
    let source = CarrySource {
        paths,
        symbols: &dict,
        reserved: &[],
        absent: AbsentWord::Known(absent_id),
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    sink.carry(
        source,
        buf,
        FileId::from(file_raw),
        [CarryTable {
            block: CarriedBlock::from(0_u32),
            table: &table,
            retained: &retained,
        }],
    )
    .expect("carry succeeds");
    sink.frontier(
        FileId::from(file_raw),
        BindingPlace(Count::from(0_usize)),
        RequestPlace::from(0_u32),
        CutFrontier::Rows {
            inputs: &[CarriedInput::Block(CarriedBlock::from(0_u32))],
            partial: &[],
        },
    );
    if let Some(raw) = notes {
        sink.notes(
            FileId::from(file_raw),
            LanguageNumber::from(0_u32),
            Bytes::from(raw.to_vec()),
        );
    }
    if let Some(text) = manifest {
        sink.manifest(FileId::from(file_raw), ManifestText::from(text.to_owned()));
    }
}

#[test]
fn file_handover_keeps_packed_rows_notes_manifest_and_joins_deterministically() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buf_a = ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let mut buf_b = ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));

    let mut base_dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent_id = base_dict.reserve(TextBytes::from(&b""[..]));
    let frozen = ryo_symbols::intern::service::freeze(base_dict);
    let reason = UnknownName {
        reason: UnknownReason::from(1_u8),
        text: ReasonName::from("unresolved"),
    };
    let vocabs = [TransferVocabulary {
        language: LanguageNumber::from(0_u32),
        reasons: std::slice::from_ref(&reason),
    }];

    let paths = [SourcePath::from("a.txt"), SourcePath::from("b.txt")];
    let mut h1 = Handover::<TestStore>::new(&frozen, AbsentWord::Known(absent_id), &vocabs);
    send_worker_file(
        &mut buf_a,
        &frozen,
        absent_id,
        &paths,
        &mut h1,
        1_u32,
        b"beta",
        Some(&[1_u8, 2_u8]),
        None,
    );
    finalize_handover(&mut h1, &Off);

    let mut h2 = Handover::<TestStore>::new(&frozen, AbsentWord::Known(absent_id), &vocabs);
    send_worker_file(
        &mut buf_b,
        &frozen,
        absent_id,
        &paths,
        &mut h2,
        0_u32,
        b"alpha",
        None,
        Some("pkg = 1"),
    );
    finalize_handover(&mut h2, &Off);

    // Join in reverse worker order; lexical path order ("a.txt" before "b.txt") still wins!
    let mut coord_store = factory.worker(WorkerShare(Count::from(1_usize)));
    let joined = join_handovers(Handovers(vec![h1, h2]), &mut coord_store, &Off);
    assert_eq!(joined.paths.len(), 2_usize);
    assert_eq!(joined.paths[0].as_ref(), "a.txt");
    assert_eq!(joined.paths[1].as_ref(), "b.txt");

    let blk_a = &joined.blocks[&BlockKey {
        file: FileId::from(0_u32),
        block: CarriedBlock::from(0_u32),
    }];
    let blk_b = &joined.blocks[&BlockKey {
        file: FileId::from(1_u32),
        block: CarriedBlock::from(0_u32),
    }];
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
    assert_eq!(<&[u8]>::from(joined.words.text(sym_a)), b"alpha");
    assert_eq!(<&[u8]>::from(joined.words.text(sym_b)), b"beta");
    assert!(sym_a < sym_b);
    assert_eq!(
        joined.manifests.get(&FileId::from(0_u32)),
        Some(&ManifestText::from("pkg = 1".to_owned()))
    );
    assert!(joined.notes.contains_key(&FileId::from(1_u32)));
    assert!(matches!(
        joined.frontiers.get(&FrontierSlotKey {
            file: FileId::from(0_u32),
            binding: BindingPlace(Count::from(0_usize)),
            request: RequestPlace::from(0_u32),
        }),
        Some(OwnedCutFrontier::Rows { .. })
    ));
}

#[test]
fn missing_destination_absent_returns_missing_public_null() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buf = ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let mut base_dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let src_absent = base_dict.reserve(TextBytes::from(&b""[..]));
    let frozen = ryo_symbols::intern::service::freeze(base_dict);

    let mut handover = Handover::<TestStore>::new(&frozen, AbsentWord::Missing, &[]);
    let dict = ryo_symbols::intern::service::layer(&frozen);
    let prep = ryo_operators::run::service::prepare(&mut buf, &carry_shape());
    let mut wr = ryo_operators::run::service::write(&mut buf, &prep, RowCount::from(1_usize));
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
    let mut sink = handover.file();
    let res = sink.carry(
        source,
        &mut buf,
        FileId::from(0_u32),
        [CarryTable {
            block: CarriedBlock::from(0_u32),
            table: &table,
            retained: &retained,
        }],
    );
    assert_eq!(res.err(), Some(TableError::MissingPublicNull));
}
