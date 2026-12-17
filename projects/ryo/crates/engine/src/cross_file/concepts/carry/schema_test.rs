//! Source numbering validates vocabulary alignment before writing cells.
use super::schema::SourceNumbers;
use super::service_test;

use crate::scan::concepts::crossing_origins::types::CarrySource;
use crate::scan::types::{AbsentWord, FileLanguage};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::errors::TableError;
use ryo_table::table::types::CellWord;
#[test]
fn unknown_reserved_slot_rejected_before_numbering() {
    let d = crate::cross_file::service_test::dictionaries(Off);
    let frozen = FrozenDictionary::default();
    let mut output = service_test::handover(&frozen, AbsentWord::Missing, &[], &d);
    let words = d.layer(&frozen);
    let ids = [TextId::from(7_u32)];
    let source = CarrySource {
        paths: &[],
        symbols: &words,
        reserved: &ids,
        absent: AbsentWord::Missing,
        language: FileLanguage::Unclaimed,
    };
    assert_eq!(
        SourceNumbers::try_from((&d, source, &mut output)).err(),
        Some(TableError::UnboundWord {
            word: CellWord::from(7_u64)
        })
    );
    assert!(output.paths.is_empty());
}
