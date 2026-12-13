//! Per-worker language opener registry bridging heterogeneous registered languages onto
//! `ryo_engine`'s `WholeFileOpeners` and `WholeFileWorker`.

use ryo_engine::{
    CrossFileSink, FileAnswers, JobRules, Scan, ScanEnv, ScanFile, ScanInputs, ScanResult,
    ScanService, ScanWorkers, WholeFileOpeners, WholeFileWorker, WorkerFile,
};
use ryo_language::{
    ByteSlice, Bytes, Demand, Dictionary, FactAnswer, FactSource, FileCompleteness, FileProject,
    FileRows, FillCompleteness, LanguageNumber, LanguagePort, NamedRequest, NumberedConsumer,
    NumberedFile, NumberedReader, Relation, RenderOutcome, RenderRequest, Symbols, TableFill,
    TypedReader, VisitRequest, WalkError,
};
use ryo_table::{StoreFactory, WorkerShare};
use ryo_tree::FileTree;
use std::sync::Arc;

/// Shareable wrapper around a composed [`Scan`] service so both `QueryPorts` and `RowsPorts`
/// can borrow the same scan service cleanly.
#[derive(Debug)]
pub(super) struct SharedScan<T>(pub(super) Arc<T>);

impl<T> Clone for SharedScan<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: ScanWorkers> ScanWorkers for SharedScan<T> {
    type Instruments = T::Instruments;
    type Locate = T::Locate;
    type Store = T::Store;
    type Host = T::Host;
    type Project = T::Project;
    type Shared<'p>
        = T::Shared<'p>
    where
        Self::Host: 'p;
    type Scratch<'s>
        = T::Scratch<'s>
    where
        Self: 's;

    fn share<'p>(&self, inputs: ScanInputs<'p, Self::Host, Self::Instruments>) -> Self::Shared<'p>
    where
        Self::Host: 'p,
    {
        self.0.share(inputs)
    }

    fn open<'s, 'p>(
        &'s self,
        shared: &'s Self::Shared<'p>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        Self::Host: 'p,
    {
        self.0.open(shared, share, rules)
    }
}

impl<T: Scan> Scan for SharedScan<T> {
    fn scan<'s, X, O>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store, Self::Instruments>,
        O: FileProject,
    {
        self.0.scan(file, scratch, findings, cross_file)
    }

    fn visit_file<O, R>(
        &self,
        file: WorkerFile<
            '_,
            '_,
            Self::Store,
            Self::Locate,
            Self::Host,
            Self::Project,
            O,
            Self::Instruments,
        >,
        reader: &mut R,
    ) -> ScanResult
    where
        O: FileProject,
        R: TypedReader<Instruments = Self::Instruments>,
    {
        self.0.visit_file(file, reader)
    }
}

/// Sized forwarding wrapper allowing a borrowed `&mut dyn FactSource` to satisfy
/// `NumberedConsumer::consume<F: FactSource>` (which requires `F: Sized`).
///
/// Note: `ryo_engine::WholeFileWorker::scan<O: FileProject>` is generic over `O` and
/// `WorkerFile` fields are crate-private to `ryo_engine`, so heterogeneous multi-language
/// dispatch in the SDK crosses `NumberedReader` once per worker open and bridges `FactSource`
/// inside `visit`.
struct BorrowedFactSource<'a, I>(
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary returned by NumberedReader::visit
    // ignore: idiomatic.arch/static-domain-interfaces - FactSource is erased across heterogeneous registered languages by NumberedReader::visit
    &'a mut dyn FactSource<Instruments = I>,
);

impl<I: instrumentation::Instruments> FactSource for BorrowedFactSource<'_, I> {
    type Instruments = I;
    fn completeness(&self) -> FileCompleteness {
        self.0.completeness()
    }

    fn fill(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary<I>,
        // ignore: idiomatic.arch/no-dyn-trait - FactSource contract boundary
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        self.0.fill(relation, demand, words, out)
    }

    fn fills_are_complete(&self) -> FillCompleteness {
        self.0.fills_are_complete()
    }

    fn named(
        &mut self,
        request: NamedRequest<'_, '_, I>,
        // ignore: idiomatic.arch/no-dyn-trait - FactSource contract boundary
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        self.0.named(request, out)
    }

    fn notes(&mut self, tree: &FileTree<I>, bytes: ByteSlice<'_>, out: &mut Bytes) {
        self.0.notes(tree, bytes, out);
    }

    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary<I>,
    ) -> Result<RenderOutcome, WalkError> {
        self.0.render(request, words)
    }
}

/// Reader adapter bridging an opened per-worker [`NumberedReader`] onto [`TypedReader`], retained
/// for the lifetime of the worker across all files it scans.
pub(super) struct WorkerReader<'s, I> {
    /// Opened per-language reader reused across every file scanned by this worker.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary returned by WalkEngine::open
    // ignore: idiomatic.arch/static-domain-interfaces - NumberedReader is erased across heterogeneous registered languages by WalkEngine::open
    inner: Option<Box<dyn NumberedReader<Instruments = I> + 's>>,
}

impl<I: instrumentation::Instruments> TypedReader for WorkerReader<'_, I> {
    type Instruments = I;
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree<I>,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer<Instruments = I>,
    ) -> Result<(), WalkError> {
        let Some(reader) = self.inner.as_mut() else {
            return Err(WalkError::Unsupported);
        };
        reader.visit(visit, tree, symbols, &mut |file, syms| {
            let mut bridged = BorrowedFactSource(file.facts);
            let sized = NumberedFile {
                tree: file.tree,
                words: file.words,
                fact_words: file.fact_words,
                named_words: file.named_words,
                fields: file.fields,
                completeness: file.completeness,
                notes: file.notes,
                facts: &mut bridged,
            };
            consume.consume(sized, syms);
        })
    }
}

/// Opened per-worker handle retaining one language reader across files.
pub(super) struct RegisteredWorker<'s, E: ScanEnv> {
    /// Borrowed scan service receiving each file visit.
    scan: &'s ScanService<E>,
    /// Retained per-worker language reader.
    reader: WorkerReader<'s, E::Instruments>,
}

impl<E: ScanEnv> WholeFileWorker<<E::Stores as StoreFactory>::Store, E::Locate, E::Host, E::Project>
    for RegisteredWorker<'_, E>
{
    type Instruments = E::Instruments;
    fn scan<O>(
        &mut self,
        file: WorkerFile<
            '_,
            '_,
            <E::Stores as StoreFactory>::Store,
            E::Locate,
            E::Host,
            E::Project,
            O,
            E::Instruments,
        >,
    ) -> ScanResult
    where
        O: FileProject,
    {
        self.scan.visit_file(file, &mut self.reader)
    }
}

/// Registry opening one retained per-worker language reader per registered [`LanguageNumber`].
///
/// Shares the composed language port with the query and cross-file services,
/// guaranteeing that ordinal indices always agree with registered languages.
#[derive(Clone, Debug)]
pub(super) struct RegisteredOpeners<L> {
    /// Registered language connections indexed by [`LanguageNumber`].
    registered: Arc<L>,
}

impl<L> RegisteredOpeners<L> {
    /// Builds an opener registry over the shared registered language connections in ordinal order.
    #[must_use = "pass RegisteredOpeners into ScanParts"]
    pub(super) const fn from_shared(registered: Arc<L>) -> Self {
        Self { registered }
    }
}

impl<E, L>
    WholeFileOpeners<
        <E::Stores as StoreFactory>::Store,
        E::Locate,
        E::Host,
        E::Project,
        ScanService<E>,
    > for RegisteredOpeners<L>
where
    E: ScanEnv,
    L: LanguagePort<Instruments = E::Instruments>,
{
    type Instruments = E::Instruments;
    type Worker<'s>
        = RegisteredWorker<'s, E>
    where
        Self: 's,
        ScanService<E>: 's;

    fn open<'s>(&'s self, number: LanguageNumber, scan: &'s ScanService<E>) -> Self::Worker<'s> {
        let index = usize::try_from(u32::from(number)).unwrap_or(usize::MAX);
        let connections = self.registered.connections();
        debug_assert!(
            index < connections.len(),
            "claimed language ordinal {} out of bounds for {} registered languages",
            u32::from(number),
            connections.len()
        );
        let reader = WorkerReader {
            inner: connections
                .get(index)
                .map(|connection| connection.walk().open()),
        };
        RegisteredWorker { scan, reader }
    }
}
