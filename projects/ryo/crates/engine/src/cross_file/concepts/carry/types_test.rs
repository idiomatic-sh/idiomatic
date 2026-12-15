//! Unit tests for `Handover` and `FileHandover` silence and path interning.

use super::interface::CarryServicePort as _;
use super::types::{Handover, TransferVocabulary};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarrySource, CarryTable};
use crate::scan::interface::CrossFileSink as _;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::FileLanguage;
use instrumentation::Off;
use ryo_language::{LanguageNumber, SourcePath};
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::{
    cells::types::FileId,
    terms::types::{ReasonName, UnknownName, UnknownReason},
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextLookup;

use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::{
    table::{
        errors::TableError,
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn},
    },
    table_write::interface::TableWriteServicePort as _,
    tables::types::WorkerShare,
};

type TestStore = Store;

#[test]
fn handover_keeps_nothing_of_a_silent_file() {
    let prefix = FrozenDictionary::default();
    let mut handover = Handover::<TestStore>::new(
        &prefix,
        AbsentWord::Missing,
        &[],
        &ryo_symbols::factory::new(Off),
    );
    {
        let carry_svc = super::factory::new(Off, ryo_symbols::factory::new(Off));
        let _silent = carry_svc.file(&mut handover);
    }
    assert_eq!(handover.record_count(), Count::from(0_usize));
    assert_eq!(handover.paths.len(), 0_usize);
    assert_eq!(
        u64::from(ryo_symbols::lookup::types::TextCount::from(&handover.words)),
        0_u64
    );
}

#[test]
fn transfer_vocabulary_reserves_distinct_ids_for_equal_spellings_across_languages() {
    let dict_service = ryo_symbols::factory::new(Off);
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
    let handover = Handover::<TestStore>::new(
        &frozen,
        AbsentWord::Missing,
        &vocabs,
        &ryo_symbols::factory::new(Off),
    );
    let lang0 = &handover.reserved_reasons[&LanguageNumber::from(0_u32)];
    let lang1 = &handover.reserved_reasons[&LanguageNumber::from(1_u32)];
    assert_ne!(lang0[0], lang1[0]);
    assert_eq!(
        dict_service.find(&handover.words, TextBytes::from(&b"ambiguous"[..])),
        TextLookup::Found(ryo_symbols::lookup::types::TextId::from(0_u32))
    );
}

#[test]
fn finalized_handover_refuses_carry_and_reserved_length_mismatch_returns_error() {
    let factory = Store::default();
    let mut buf =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let base_dict_service = ryo_symbols::factory::new(Off);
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
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("name".to_owned()),
            kind: CellKind::Symbol,
        },
    ]);
    let prep = buf.writes().prepare(&shape);
    let mut wr = buf.writes().write(&prep, RowCount::from(1_usize));
    wr.row(&[CellWord::from(0_u64), CellWord::from(0_u64)]);
    let table = wr.finish();
    let paths = [SourcePath::from("only.txt")];
    let retained = [ColumnNumber::from(0_u32), ColumnNumber::from(1_u32)];
    let dict = ryo_symbols::factory::new(Off).layer(&frozen);

    // Reserved-reason length mismatch is rejected instead of silently truncated.
    let mut h_mismatch = Handover::<TestStore>::new(
        &frozen,
        AbsentWord::Known(absent_id),
        &vocabs,
        &ryo_symbols::factory::new(Off),
    );
    let bad_source = CarrySource {
        paths: &paths,
        symbols: &dict,
        reserved: &[],
        absent: AbsentWord::Known(absent_id),
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
    };
    let carry_svc = super::factory::new(Off, ryo_symbols::factory::new(Off));
    let res = carry_svc.file(&mut h_mismatch).carry(
        bad_source,
        &mut buf,
        FileId::from(0_u32),
        [CarryTable {
            block: CarriedBlock::from(0_u32),
            table: &table,
            retained: &retained,
        }],
    );
    assert!(matches!(res, Err(TableError::UnboundWord { .. })));

    // Calling file() after finalize refuses carry and commits nothing on drop.
    let mut h_final = Handover::<TestStore>::new(
        &frozen,
        AbsentWord::Known(absent_id),
        &[],
        &ryo_symbols::factory::new(Off),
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
        let err = sink.carry(
            ok_source,
            &mut buf,
            FileId::from(0_u32),
            [CarryTable {
                block: CarriedBlock::from(0_u32),
                table: &table,
                retained: &retained,
            }],
        );
        assert!(matches!(err, Err(TableError::UnboundFile { .. })));
    }
    assert_eq!(h_final.record_count(), Count::from(0_usize));
}
