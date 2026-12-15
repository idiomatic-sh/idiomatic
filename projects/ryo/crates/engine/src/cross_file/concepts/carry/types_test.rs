//! Unit tests for `Handover` and `FileHandover` silence and path interning.

use super::service::CarryService;
use super::types::{Handover, TransferVocabulary};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarrySource, CarryTable};
use crate::scan::interface::CrossFileSink as _;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::FileLanguage;
use instrumentation::Off;
use ryo_language::{LanguageNumber, SourcePath};
use ryo_relations::{
    cells::types::FileId,
    terms::types::{ReasonName, UnknownName, UnknownReason},
};
use ryo_symbols::intern::interface::InternServicePort as _;

use ryo_symbols::{lookup::{types::{FrozenDictionary, TextBytes, TextLookup}, interface::LookupServicePort as _}, intern::interface::InternServicePort as _};
use ryo_table::StoreFactory as _;
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, RowCount, Shape, ShapeColumn, TableError,
    TableWrite as _, WorkerShare,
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
        let _silent = handover.file();
    }
    assert_eq!(handover.record_count(), Count::from(0_usize));
    assert_eq!(handover.paths.len(), 0_usize);
    assert_eq!(u64::from(handover.words.count()), 0_u64);
}

#[test]
fn transfer_vocabulary_reserves_distinct_ids_for_equal_spellings_across_languages() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let _ordinary = ryo_symbols::intern::interface::InternServicePort::intern(&mut dict, TextBytes::from(&b"ambiguous"[..]));
    let frozen = ryo_symbols::intern::service::freeze(dict);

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
        handover.words.find(TextBytes::from(&b"ambiguous"[..])),
        TextLookup::Found(ryo_symbols::lookup::types::TextId::from(0_u32))
    );
}

#[test]
fn finalized_handover_refuses_carry_and_reserved_length_mismatch_returns_error() {
    let factory = Store::default();
    let mut buf =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut base_dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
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
    let prep = ryo_operators::run::service::prepare(&mut buf, &shape);
    let mut wr = ryo_operators::run::service::write(&mut buf, &prep, RowCount::from(1_usize));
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
    let res = h_mismatch.file().carry(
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
    CarryService::new(Off, ryo_symbols::factory::new(Off)).finalize_handover(&mut h_final);
    let ok_source = CarrySource {
        paths: &paths,
        symbols: &dict,
        reserved: &[],
        absent: AbsentWord::Known(absent_id),
        language: FileLanguage::Unclaimed,
    };
    {
        let mut sink = h_final.file();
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
