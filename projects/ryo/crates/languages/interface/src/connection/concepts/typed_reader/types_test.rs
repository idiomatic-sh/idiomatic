//! Format a file without touching its deferred model.
use super::types::NumberedFile;
use crate::author::types::ByteSlice;
use crate::author::types::Bytes;
use crate::author::types::SyntaxCompleteness;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::types::FileCompleteness;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_tree::trees::interface::TreesServicePort as _;

#[test]
fn numbered_file_formats_debug() {
    let tree = crate::author::types_test::fixture_trees::new(Off).empty();
    let mut fact_words =
        crate::author::types_test::fixture_symbols::new(Off).layer(&FrozenDictionary::default());
    let mut named_words =
        crate::author::types_test::fixture_symbols::new(Off).layer(&FrozenDictionary::default());
    let fields = FieldNames::default();
    let notes = Bytes::default();
    let file = NumberedFile {
        source: ByteSlice::default(),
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
