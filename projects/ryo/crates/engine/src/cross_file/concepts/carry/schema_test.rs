//! Source numbering validates vocabulary alignment before writing cells.
use super::schema::SourceNumbers;
use super::service_test;
use ryo_language::author::types::SourcePath;

use crate::answers::types::AbsentWord;
use crate::scan::types::CarrySource;
use crate::scan::types::FileLanguage;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::errors::TableError;
use ryo_table::table::types::CellWord;
#[test]
fn unknown_reserved_slot_rejected_before_numbering() {
    let dictionaries = crate::cross_file::service_test::dictionaries(Off);
    let frozen = FrozenDictionary::default();
    let mut output = service_test::handover(&frozen, AbsentWord::Missing, &[], &dictionaries);
    let words = dictionaries.layer(&frozen);
    let ids = [TextId::from(7_u32)];
    let source = CarrySource {
        paths: &[SourcePath::from("declared.rs")],
        symbols: &words,
        reserved: &ids,
        absent: AbsentWord::Missing,
        language: FileLanguage::Unclaimed,
    };
    assert_eq!(
        SourceNumbers::try_from((&dictionaries, source, &mut output)).err(),
        Some(TableError::UnboundWord {
            word: CellWord::from(7_u64)
        })
    );
    assert_eq!(output.paths.len(), 0_usize);
}
