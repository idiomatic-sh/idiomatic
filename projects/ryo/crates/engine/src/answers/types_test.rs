//! Unit tests for `AnswerWords`, `AnswerWordsRead`, and answer vocabulary types.
use super::interface::AnswersServicePort as _;
use super::types::{AnswerText, AnswerWord, AnswerWords, AnswerWordsIndex};
use instrumentation::Off;
use ryo_language::author::types::SourcePath;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::CellWord;

#[test]
fn answer_words_interns_and_reads_symbols_and_paths() {
    let mut words = AnswerWordsIndex::default();
    let service = super::factory::new(Off);
    let (sym_id, origin) = {
        let sym = service
            .intern_symbol(&mut words, TextBytes::from(&b"alpha"[..]))
            .expect("intern symbol");
        let dup_sym = service
            .intern_symbol(&mut words, TextBytes::from(&b"alpha"[..]))
            .expect("dedup symbol");
        assert_eq!(sym, dup_sym);
        let first = service
            .intern_path(&mut words, SourcePath::from("src/a.txt"))
            .expect("intern first path");
        let dup = service
            .intern_path(&mut words, SourcePath::from("src/a.txt"))
            .expect("dedup path");
        assert_eq!(first, dup);
        (sym, first)
    };
    let shared = AnswerWords::from(&words);
    let guard = service.read(&shared);
    assert_eq!(
        service.text(&guard, CellWord::from(u64::from(u32::from(sym_id)))),
        AnswerWord::Known(AnswerText::from("alpha".to_owned()))
    );
    assert_eq!(
        service.text(&guard, CellWord::from(99_u64)),
        AnswerWord::Unknown
    );
    assert_eq!(
        service.path(&guard, CellWord::from(u64::from(u32::from(origin)))),
        AnswerWord::Known(AnswerText::from("src/a.txt".to_owned()))
    );
    assert_eq!(
        service.path(&guard, CellWord::from(99_u64)),
        AnswerWord::Unknown
    );
    let owned: String = AnswerText::from("alpha".to_owned()).into();
    assert_eq!(owned, "alpha");
}
