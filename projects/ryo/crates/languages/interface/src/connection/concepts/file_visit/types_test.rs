//! Unit tests for `FileFacts` debug formatting.

use super::types::FileFacts;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, Bytes, SourcePath};
use crate::connection::concepts::fact_source::interface::FactSource;
use crate::connection::errors::WalkError;
use crate::connection::types::{
    FactAnswer, FileCompleteness, FileRows, FillCompleteness, NamedRequest,
};
use crate::{FileTreeFactory, FileTrees as _};
use ryo_operators::{Demand, RenderOutcome, RenderRequest};
use ryo_relations::{AbsenceCause, FileId, Relation};
use ryo_symbols::Dictionary;
use ryo_table::TableFill;
use ryo_tree::FileTree;

struct DummyFacts;

impl FactSource for DummyFacts {
    type Instruments = instrumentation::Off;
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
        _: &mut Dictionary<instrumentation::Off>,
        _: &mut dyn TableFill,
    ) -> FactAnswer {
        FactAnswer::Refused(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _: NamedRequest<'_, '_, instrumentation::Off>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
    }
    fn notes(&mut self, _: &FileTree<instrumentation::Off>, _: ByteSlice<'_>, _: &mut Bytes) {}
    fn render(
        &mut self,
        _: RenderRequest<'_>,
        _: &mut Dictionary<instrumentation::Off>,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

#[test]
fn file_facts_formats_debug() {
    let tree = FileTreeFactory::new(instrumentation::Off).empty();
    let mut facts = DummyFacts;
    let payload = FileFacts {
        tree: &tree,
        source: ByteSlice::from(&b"src"[..]),
        file: FileId::from(3_u32),
        path: SourcePath::from("a.src"),
        facts: &mut facts,
    };
    let text = format!("{payload:?}");
    assert!(text.contains("FileFacts"), "Debug output names FileFacts");
    assert!(text.contains("a.src"), "Debug output includes path");
}
