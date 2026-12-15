//! Unit tests for `AnswerWords`, `AnswerWordsRead`, and answer vocabulary types.

use super::types::{AnswerText, AnswerWord, AnswerWords};
use ryo_language::SourcePath;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::CellWord;

#[test]
fn answer_words_interns_and_reads_symbols_and_paths() {
    let words = AnswerWords::new();
    let (sym_id, origin) = words.with_write(|inner| {
        let sym = inner
            .intern_symbol_bytes(TextBytes::from(&b"alpha"[..]))
            .expect("intern symbol");
        let dup_sym = inner
            .intern_symbol_bytes(TextBytes::from(&b"alpha"[..]))
            .expect("dedup symbol");
        assert_eq!(sym, dup_sym);
        let first = inner
            .intern_path(SourcePath::from("src/a.txt"))
            .expect("intern first path");
        let dup = inner
            .intern_path(SourcePath::from("src/a.txt"))
            .expect("dedup path");
        assert_eq!(first, dup);
        (sym, first)
    });
    let shared = words.clone();
    let guard = shared.read();
    assert_eq!(
        guard.text(CellWord::from(u64::from(u32::from(sym_id)))),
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
