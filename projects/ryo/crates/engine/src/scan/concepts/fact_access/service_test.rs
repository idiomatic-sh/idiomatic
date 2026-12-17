//! Unit tests for `RefusingFile` implementing `FactAccess`.
use super::interface::FactAccessServicePort;

use crate::scan::service_test::fake_store::Store;
use instrumentation::Off;
use ryo_language::AbsenceCause;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort, FileFactsServicePort, NamedFillServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FileRows;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::NamedRequest;
use ryo_operators::operator_catalog::errors::RenderContext;
use ryo_operators::prepare::types::Demand;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Position;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort;

#[test]
fn absent_file_can_only_be_expressed_as_none() {
    fn option_size<A>(_: &A) -> usize
    where
        A: FactAccessServicePort,
    {
        size_of::<Option<A::Empty<'_>>>()
    }
    let size = option_size(&super::factory::new(Off));
    assert_eq!(size, 0_usize);
}

/// Check both plain and instrumented providers against the no-language contract.
fn check_file<F>(source: &mut F)
where
    F: FileFactsServicePort,
{
    let comp = source.completeness();
    assert_eq!(comp.syntax, SyntaxCompleteness::Complete);
    assert_eq!(comp.lexical, SyntaxCompleteness::Complete);
    assert_eq!(source.fills_are_complete(), FillCompleteness::Complete);

    let mut store: Store = Store::default();
    let frozen = FrozenDictionary::default();
    let mut dict = ryo_symbols::factory::new(
        Off,
        ryo_symbols::lookup::factory::new(Off, ryo_symbols::history::factory::new(Off)),
    )
    .layer(&frozen);
    let prepared = Tables::prepare(&mut store, &Shape::from(Vec::new()));
    let mut filler = Tables::write_filled(&mut store, &prepared);
    let ans = F::Fill::from((&mut *source, &mut filler)).fill(
        Relation::SyntaxTree,
        &Demand::Exists,
        &mut dict,
    );
    assert_eq!(ans, FactAnswer::Refused(AbsenceCause::NoSuchConstruct));

    let tree = TreesServicePort::empty(&crate::scan::service_test::fake_store::trees(Off));
    let mut fillers = [&mut filler];
    let named = F::Named::from((&mut *source, &mut fillers[..])).named(NamedRequest {
        relations: &[],
        words: &mut dict,
    });
    assert_eq!(named.len(), 0_usize);

    let mut notes = Bytes::default();
    source.notes(tree.as_ref(), ByteSlice::from(&b""[..]), &mut notes);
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

#[test]
fn bound_facts_preserves_provider_refusal() {
    check(&super::factory::new(Off));
}
fn check<A>(worker: &A)
where
    A: FactAccessServicePort,
{
    let mut source = RefusingFile;
    let mut bound = A::File::from((worker, &mut source));
    check_file(&mut bound);
}

/// A claimed file that has no facts of the requested kind.
pub(crate) struct RefusingFile;
pub(crate) struct TestDestination<'a, T> {
    source: &'a mut RefusingFile,
    sink: T,
}
impl<'a, T> From<(&'a mut RefusingFile, T)> for TestDestination<'a, T> {
    fn from((source, sink): (&'a mut RefusingFile, T)) -> Self {
        Self { source, sink }
    }
}
impl<T: TableFill> CatalogFillServicePort for TestDestination<'_, &mut T> {
    fn fill(self, _relation: Relation, _demand: &Demand, _words: &mut Dictionary) -> FactAnswer {
        let _destination = (self.source, self.sink);
        FactAnswer::Refused(AbsenceCause::NoSuchConstruct)
    }
}

impl<T: TableFill> NamedFillServicePort for TestDestination<'_, &mut [&mut T]> {
    fn named(self, _request: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        let _destination = (self.source, self.sink);
        Vec::new()
    }
}

impl FileFactsServicePort for RefusingFile {
    type Fill<'a, T>
        = TestDestination<'a, &'a mut T>
    where
        Self: 'a,
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = TestDestination<'a, &'a mut [&'b mut T]>
    where
        Self: 'a,
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }

    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn notes(&mut self, _tree: &FileColumns, _bytes: ByteSlice<'_>, _out: &mut Bytes) {}

    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}
