//! Unit-test [`RouteServicePort`] factory binding empty project/opener witnesses to `route::factory::new`.
use super::tables::Store as TestStore;
use crate::domain::route::factory as route_factory;
use crate::domain::route::interface::RouteServicePort;
use core::marker::PhantomData;
use instrumentation::{Instruments, Off};
use ryo_engine::project_tables::interface::{
    FileTablesServicePort, ProjectTablesServicePort, WitnessServicePort,
};
use ryo_engine::project_tables::types::{FileTablesRequest, ProjectFileRead, WitnessAvailability};
use ryo_engine::scan::errors::FileRefusal;
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, TypedReaderServicePort, VisitServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{NoteRequest, VisitRequest};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_tree::locate::factory as locate_factory;
use ryo_tree::locate::interface::LocateServicePort;

/// No-op project table witness for unit-test `RouteServicePort` construction.
struct EmptyWitness<'a, W>(PhantomData<(&'a EmptyProject, &'a mut W)>);

impl<'a, W> From<(&'a EmptyProject, &'a mut W)> for EmptyWitness<'a, W> {
    fn from(_value: (&'a EmptyProject, &'a mut W)) -> Self {
        Self(PhantomData)
    }
}

impl<W> WitnessServicePort for EmptyWitness<'_, W> {
    fn witness(
        self,
        _part: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
    ) -> WitnessAvailability {
        WitnessAvailability::Unavailable
    }
}

/// No-op project file table filler for unit-test `RouteServicePort` construction.
struct EmptyFileTables<'a, O, W>(PhantomData<(&'a EmptyProject, &'a O, &'a mut [W])>);

impl<'a, O, W> From<(&'a EmptyProject, (&'a O, &'a mut [W]))> for EmptyFileTables<'a, O, W> {
    fn from(_value: (&'a EmptyProject, (&'a O, &'a mut [W]))) -> Self {
        Self(PhantomData)
    }
}

impl<O, W> FileTablesServicePort for EmptyFileTables<'_, O, W> {
    fn file_tables(self, _request: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        Ok(ProjectFileRead::default())
    }
}

/// No-op project tables witness for unit-test `RouteServicePort` construction.
struct EmptyProject;

impl<K: Instruments> ProjectTablesServicePort<K> for EmptyProject {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }

    type Witness<'a, W>
        = EmptyWitness<'a, W>
    where
        Self: 'a,
        W: TableFillServicePort + 'a;

    type File<'a, O, W>
        = EmptyFileTables<'a, O, W>
    where
        Self: 'a,
        O: FileProjectServicePort + 'a,
        W: TableFillServicePort + 'a;
}

/// No-op visit session for unit-test `RouteServicePort` construction.
struct EmptyVisit<'a, C>(PhantomData<&'a mut C>);

impl<'a, C: NumberedConsumerServicePort> From<(&'a mut EmptyReader, &'a mut C)>
    for EmptyVisit<'a, C>
{
    fn from(_value: (&'a mut EmptyReader, &'a mut C)) -> Self {
        Self(PhantomData)
    }
}

impl<C: NumberedConsumerServicePort> VisitServicePort for EmptyVisit<'_, C> {
    fn visit(&mut self, _visit: VisitRequest<'_>, _symbols: &mut Symbols) -> Result<(), WalkError> {
        Ok(())
    }
}

/// No-op typed reader for unit-test `RouteServicePort` construction.
struct EmptyReader;

impl TypedReaderServicePort for EmptyReader {
    type Session<'a, C>
        = EmptyVisit<'a, C>
    where
        C: NumberedConsumerServicePort + 'a;

    fn release_tree(&mut self) {}
}

/// No-op whole-file openers for unit-test `RouteServicePort` construction.
struct EmptyOpeners<I>(PhantomData<fn() -> I>);

impl<I: Instruments> WholeFileOpenersServicePort for EmptyOpeners<I> {
    type Instruments = I;
    type Reader<'s>
        = EmptyReader
    where
        Self: 's;

    fn open(&self, _number: LanguageNumber) -> Self::Reader<'_> {
        EmptyReader
    }
}

/// Binds an inferred locator type to [`route_factory::new`] for unit tests.
fn bind_route<L, I>(_locate: L, kit: I) -> impl RouteServicePort + Clone
where
    L: LocateServicePort + Clone + Send + Sync,
    I: Instruments,
{
    route_factory::new::<TestStore, EmptyProject, L, EmptyOpeners<I>, I>(
        EmptyOpeners(PhantomData),
        kit,
    )
}

/// Constructs a production [`RouteServicePort`] bound to `kit` for unit tests.
pub(crate) fn new<I>(kit: I) -> impl RouteServicePort + Clone
where
    I: Instruments,
{
    bind_route(locate_factory::new(Off), kit)
}
