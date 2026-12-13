//! Verify that the full walk dispatches through a substituted Rust file reader.

use super::readers::source_location::composition::SourceLocationItem;
use super::service::RustRelations;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::interface::{FileCell, FileView as _, ReadFile};
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::model::types::ReadIndexes;
use crate::domain::relations::collections::relations::function::item::FunctionItem;
use crate::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem;
use crate::fixtures::contract::{Collect, QuietKit};
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::{
    ByteSlice, ByteSpan, Diagnostic, Dictionary, ElementReadsService, Elements, FileId, KindBits,
    Position, Relation, Symbols,
};
use std::cell::Cell;

/// Records visits and conversions independently of the dispatcher's instrumentation.
#[derive(Clone)]
struct TracedReader<'a> {
    /// Calls to the selected traversal.
    visits: &'a Cell<usize>,
    /// Calls to the selected cell conversion.
    conversions: &'a Cell<usize>,
    /// Source locations read from the selected view.
    spans: &'a Cell<usize>,
    /// Diagnostic traversals on the selected view.
    diagnostics: &'a Cell<usize>,
}

impl ReadFile for TracedReader<'_> {
    fn split<'a>(
        &self,
        file: &'a mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
    ) -> FileParts<'a> {
        ElementReadsService.split(file)
    }

    fn element_kind(&self, elements: &Elements, at: Position) -> KindBits {
        ElementReadsService.element_kind(elements, at)
    }

    fn element_span(&self, elements: &Elements, at: Position) -> ByteSpan {
        self.spans.set(self.spans.get() + 1);
        ElementReadsService.element_span(elements, at)
    }

    fn file_diagnostics<'e>(
        &self,
        elements: &'e Elements,
    ) -> impl Iterator<Item = Diagnostic<'e>> + 'e {
        self.diagnostics.set(self.diagnostics.get() + 1);
        ElementReadsService.file_diagnostics(elements)
    }

    fn child_positions<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'e {
        ElementReadsService.child_positions(elements, at)
    }

    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position> {
        self.visits.set(self.visits.get() + 1);
        ElementReadsService.visited(elements, scope)
    }

    fn cell<T>(
        &self,
        value: T,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
    ) -> T
    where
        T: FileCell,
    {
        self.conversions.set(self.conversions.get() + 1);
        ElementReadsService.cell(value, symbols, source, words)
    }
}

/// Require the same complete set of relation implementations as the production walk.
fn traced_worker(reader: TracedReader<'_>) -> impl RustRelations + '_ {
    crate::build_files(reader, QuietKit)
}

/// Source, expected functions, and diagnostic traversals.
const CASES: &[Case<&str, (usize, usize), ()>] = &[Case {
    name: CaseName("relation_rows_use_the_selected_reader_after_splitting"),
    word: Word::Succeeds,
    input: || "fn f() {}",
    expect: Expect::Value((1, 1)),
}];

/// Exercise the selected relation reader on a scripted file.
fn probe(source: &str) -> (usize, usize) {
    let visits = Cell::new(0);
    let conversions = Cell::new(0);
    let spans = Cell::new(0);
    let diagnostics = Cell::new(0);
    let worker = traced_worker(TracedReader {
        visits: &visits,
        conversions: &conversions,
        spans: &spans,
        diagnostics: &diagnostics,
    });
    let piece = tree_of(source).unwrap_or_else(|| panic!("scripted function missing"));
    let (mut elements, mut symbols, text) = table_of(&piece);
    let positions = ElementReadsService
        .visited(&elements, VisitScope::WithExpansions)
        .count();
    let mut file = RustFile {
        shapes: &crate::rust_shapes(QuietKit),
        elements: &mut elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
        symbols: &mut symbols,
        model: &mut ReadIndexes::default(),
    };
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(QuietKit),
        &ryo_language::FrozenDictionary::default(),
    );
    let mut rows = Collect::default();
    worker.fill_relation::<FunctionItem>(&mut file, &mut words, &mut rows);
    let functions = rows
        .by_relation
        .get(&Relation::Function)
        .map_or(0, Vec::len);
    assert_eq!(visits.get(), 1);
    assert_eq!(conversions.get(), 1);

    worker.fill_relation::<SourceLocationItem>(&mut file, &mut words, &mut rows);
    assert_eq!(
        rows.by_relation
            .get(&Relation::SourceLocation)
            .map(Vec::len),
        Some(positions)
    );
    assert_eq!(spans.get(), positions);

    worker.fill_relation::<SyntaxErrorItem>(&mut file, &mut words, &mut rows);
    assert!(!rows.by_relation.contains_key(&Relation::SyntaxError));
    (functions, diagnostics.get())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(probe(input)));
}
