//! Unit tests for `NoFactSource` implementing `FactAccess`.

use super::interface::FactAccess as _;
use super::types::NoFactSource;
use crate::scan::service_test::fake_store::Store;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, FactAnswer, FieldRequest, FilePath, FileProject,
    FillCompleteness, LanguageNaming, NamedRequest, NoteRequest, ObservedEntries,
    ObservedEntryState, ProjectSearchScope, SourcePath, Symbols, SyntaxCompleteness, WalkRequest,
};
use ryo_operators::{Demand, RenderContext, RenderOutcome, RenderRequest};
use ryo_relations::{FileId, Relation};
use ryo_symbols::FrozenDictionary;
use ryo_symbols::intern::service::layer;
use ryo_table::{Position, Shape, Tables};
use ryo_tree::FileTree;
use std::path::Path;

struct NoProject {
    scope: ProjectSearchScope,
}

impl FileProject for NoProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

#[test]
fn no_fact_source_returns_complete_refused_and_not_applicable_defaults() {
    let mut source = NoFactSource;
    let comp = source.completeness();
    assert_eq!(comp.syntax, SyntaxCompleteness::Complete);
    assert_eq!(comp.lexical, SyntaxCompleteness::Complete);
    assert_eq!(source.fills_are_complete(), FillCompleteness::Complete);

    let mut store: Store = Store::default();
    let frozen = FrozenDictionary::default();
    let mut dict = layer(&frozen);
    let prepared = Tables::prepare(&mut store, &Shape::from(Vec::new()));
    let mut filler = Tables::write_filled(&mut store, &prepared);
    let ans = source.fill(
        Relation::SyntaxTree,
        &Demand::Exists,
        &mut dict,
        &mut filler,
    );
    assert_eq!(ans, FactAnswer::Refused(AbsenceCause::NoSuchConstruct));

    let tree = FileTree::default();
    let mut symbols = Symbols::default();
    let project = NoProject {
        scope: ProjectSearchScope::default(),
    };
    let mut fillers = [filler];
    let named = source.named(
        NamedRequest {
            tree: &tree,
            relations: &[],
            request: WalkRequest {
                path: SourcePath::from("a.src"),
                file: FileId::from(1_u32),
                source: ByteSlice::from(&b""[..]),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Unwanted,
            },
            project: &project,
            words: &mut dict,
            symbols: &mut symbols,
        },
        &mut fillers,
    );
    assert_eq!(named.len(), 0_usize);

    let mut notes = Bytes::default();
    source.notes(&tree, ByteSlice::from(&b""[..]), &mut notes);
    assert_eq!(Vec::<u8>::from(notes), Vec::<u8>::new());

    let context = RenderContext::from(String::new());
    let rendered = source
        .render(
            RenderRequest {
                node: Position::from(0_u32),
                context: &context,
            },
            &mut dict,
        )
        .expect("render ok");
    assert!(matches!(rendered, RenderOutcome::NotApplicable));
}
