//! Format a file without touching its deferred model.
use super::types::NumberedFile;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::types::Bytes;
use crate::connection::concepts::facts;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::types::FileCompleteness;
use crate::walk::concepts::numbered::service_test::SpelledWalk;
use crate::{Dictionaries as _, FileTrees as _};
use instrumentation::Off;
use ryo_relations::cells;
use ryo_symbols::lookup::types::FrozenDictionary;

#[test]
fn numbered_file_formats_debug() {
    let tree = crate::testing::trees::factory::new(Off).empty();
    let mut fact_words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let mut named_words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let fields = FieldNames::default();
    let notes = Bytes::default();
    let worker = SpelledWalk;
    let encoder = cells::factory::new(Off);
    let provider = facts::factory::new(&worker, &encoder, &Off);
    let mut model = ();
    let mut facts = provider.open(&mut model);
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
        facts: &mut facts,
    };
    let text = format!("{file:?}");
    assert!(
        text.contains("NumberedFile"),
        "Debug output names NumberedFile"
    );
}
