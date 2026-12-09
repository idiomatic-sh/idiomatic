//! Unit tests for `Handover` and `FileHandover` silence and path interning.

use super::types::{Handover, TransferVocabulary};
use crate::scan::concepts::answers::types::AbsentWord;
use instrumentation::Off;
use ryo_language::LanguageNumber;
use ryo_relations::{ReasonName, UnknownName, UnknownReason};
use ryo_store::{ColumnPoolService, Store};
use ryo_symbols::{FrozenDictionary, Lookup as _, TextBytes, TextLookup};
use ryo_table::Count;

type TestStore = Store<ColumnPoolService<Off>, Off>;

#[test]
fn handover_keeps_nothing_of_a_silent_file() {
    let prefix = FrozenDictionary::default();
    let mut handover = Handover::<TestStore>::new(&prefix, AbsentWord::Missing, &[]);
    {
        let _silent = handover.file();
    }
    assert_eq!(handover.record_count(), Count::from(0_usize));
    assert_eq!(handover.state().paths.len(), 0_usize);
    assert_eq!(u64::from(handover.state().words.count()), 0_u64);
}

#[test]
fn transfer_vocabulary_reserves_distinct_ids_for_equal_spellings_across_languages() {
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let _ordinary = ryo_symbols::Intern::intern(&mut dict, TextBytes::from(&b"ambiguous"[..]));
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
    let handover = Handover::<TestStore>::new(&frozen, AbsentWord::Missing, &vocabs);
    let lang0 = &handover.state().reserved_reasons[&LanguageNumber::from(0_u32)];
    let lang1 = &handover.state().reserved_reasons[&LanguageNumber::from(1_u32)];
    assert_ne!(lang0[0], lang1[0]);
    assert_eq!(
        handover
            .state()
            .words
            .find(TextBytes::from(&b"ambiguous"[..])),
        TextLookup::Found(ryo_symbols::TextId::from(0_u32))
    );
}
