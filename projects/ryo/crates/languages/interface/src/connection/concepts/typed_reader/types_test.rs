//! Format a file without touching its deferred model.
use super::types::NumberedFile;
use crate::author::types::Bytes;
use crate::author::types::SyntaxCompleteness;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::types::FileCompleteness;
use crate::{Dictionaries as _, FileTrees as _};
use instrumentation::Off;
use ryo_symbols::lookup::types::FrozenDictionary;

#[test]
fn numbered_file_formats_debug() {
    let tree = crate::testing::trees::factory::new(Off).empty();
    let mut fact_words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let mut named_words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let fields = FieldNames::default();
    let notes = Bytes::default();
    let file = NumberedFile {
        tree: tree.as_ref(),
        words: &[],
        fact_words: &mut fact_words,
        named_words: &mut named_words,
        fields: &fields,
        completeness: FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        },
        notes: &notes,
    };
    let text = format!("{file:?}");
    assert!(
        text.contains("NumberedFile"),
        "Debug output names NumberedFile"
    );
}
