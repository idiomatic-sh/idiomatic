//! Symbols and paths occupy independent namespaces in a shared answer dictionary.
use crate::subject::answers::interface::AnswersServicePort as _;
use crate::subject::answers::types::{AnswerText, AnswerWord, AnswerWords, AnswerWordsIndex};
use instrumentation::Off;
use ryo_language::author::types::SourcePath;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::CellWord;

#[test]
fn public_contract() {
    let publisher = crate::subject::answers::factory::new(Off);
    let mut words = AnswerWordsIndex::default();
    let invalid = publisher.intern_symbol(&mut words, TextBytes::from(&[0xff_u8][..]));
    let _refusal = invalid.expect_err("invalid UTF-8 cannot be retained as a symbol");
    let symbol = publisher
        .intern_symbol(&mut words, TextBytes::from(&b"name"[..]))
        .expect("valid");
    let path = publisher
        .intern_path(&mut words, SourcePath::from("file.py"))
        .expect("path");
    assert_eq!(u32::from(symbol), 0);
    assert_eq!(u32::from(path), 0);
    let shared = AnswerWords::from(&words);
    let read = publisher.read(&shared);
    let first = CellWord::from(0_u64);
    assert_eq!(
        publisher.text(&read, first),
        AnswerWord::Known(AnswerText::from("name".to_owned()))
    );
    assert_eq!(
        publisher.path(&read, first),
        AnswerWord::Known(AnswerText::from("file.py".to_owned()))
    );
    assert_eq!(
        publisher.text(&read, CellWord::from(u64::MAX)),
        AnswerWord::Unknown
    );
}
