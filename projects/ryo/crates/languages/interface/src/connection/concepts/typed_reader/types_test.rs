//! Unit tests for `NumberedFile` debug formatting.

use super::types::NumberedFile;
use crate::Dictionaries as _;
use crate::FileTrees as _;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, Bytes};
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::errors::WalkError;
use crate::connection::interface::FactSource;
use crate::connection::types::{
    FactAnswer, FileCompleteness, FileRows, FillCompleteness, NamedRequest,
};
use ryo_operators::{Demand, RenderOutcome, RenderRequest};
use ryo_relations::{catalog::types::Relation, terms::types::AbsenceCause};
use ryo_symbols::{intern::types::Dictionary, lookup::types::FrozenDictionary};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;

struct DummyFacts;

impl FactSource for DummyFacts {
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fill(
        &mut self,
        _: Relation,
        _: &Demand,
        _: &mut Dictionary,
        _: &mut dyn TableFill,
    ) -> FactAnswer {
        FactAnswer::Refused(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
    fn notes(&mut self, _: &crate::FileColumns, _: ByteSlice<'_>, _: &mut Bytes) {}
    fn render(
        &mut self,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

#[test]
fn numbered_file_formats_debug() {
    let tree = crate::testing::trees::factory::new(instrumentation::Off).empty();
    let mut fact_words =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let mut named_words =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let fields = FieldNames::default();
    let notes = Bytes::default();
    let mut facts = DummyFacts;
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
