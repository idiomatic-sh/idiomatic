//! Unit tests for `AnswerWords`, `AnswerWordsRead`, and answer vocabulary types.

use super::types::{AnswerText, AnswerWord, AnswerWords};
use ryo_language::SourcePath;
use ryo_symbols::{TextBytes, TextId};
use ryo_table::CellWord;

#[test]
fn answer_words_interns_and_reads_symbols_and_paths() {
    let words = AnswerWords::new();
    let origin = words.with_write(|inner| {
        inner
            .insert_symbol_bytes(TextId::from(7_u32), TextBytes::from(&b"alpha"[..]))
            .expect("intern symbol");
        let first = inner
            .intern_path(SourcePath::from("src/a.txt"))
            .expect("intern first path");
        let dup = inner
            .intern_path(SourcePath::from("src/a.txt"))
            .expect("dedup path");
        assert_eq!(first, dup);
        first
    });
    let shared = words.clone();
    let guard = shared.read();
    assert_eq!(
        guard.text(CellWord::from(7_u64)),
        AnswerWord::Known(AnswerText::from("alpha".to_owned()))
    );
    assert_eq!(guard.text(CellWord::from(99_u64)), AnswerWord::Unknown);
    assert_eq!(
        guard.path(CellWord::from(u64::from(u32::from(origin)))),
        AnswerWord::Known(AnswerText::from("src/a.txt".to_owned()))
    );
    assert_eq!(guard.path(CellWord::from(99_u64)), AnswerWord::Unknown);
    let owned: String = AnswerText::from("alpha".to_owned()).into();
    assert_eq!(owned, "alpha");
}
