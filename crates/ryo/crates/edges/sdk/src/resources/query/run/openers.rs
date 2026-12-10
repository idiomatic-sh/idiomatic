//! Per-worker language opener registry bridging heterogeneous registered languages onto
//! `ryo_engine`'s `WholeFileOpeners` and `WholeFileWorker`.

use super::composition::{SdkProjectPopulation, SdkScanEnv, SdkWorkerStore};
use instrumentation::Instruments;
use ryo_engine::{
    Scan as _, ScanResult, ScanService, WholeFileOpeners, WholeFileWorker, WorkerFile,
};
use ryo_language::{
    ByteSlice, Bytes, Demand, Dictionary, FactAnswer, FactSource, FileCompleteness, FileProject,
    FileRows, FillCompleteness, LanguageConnection, LanguageNumber, NamedRequest, NumberedConsumer,
    NumberedFile, NumberedReader, Relation, RenderOutcome, RenderRequest, Symbols, TableFill,
    TypedReader, VisitRequest, WalkError,
};
use ryo_query::RequestHosts;
use ryo_tree::{FileTree, LocateService};
use std::sync::Arc;

/// Sized forwarding wrapper allowing a borrowed `&mut dyn FactSource` to satisfy
/// `NumberedConsumer::consume<F: FactSource>` (which requires `F: Sized`).
///
/// Note: `ryo_engine::WholeFileWorker::scan<O: FileProject>` is generic over `O` and
/// `WorkerFile` fields are crate-private to `ryo_engine`, so heterogeneous multi-language
/// dispatch in the SDK crosses `NumberedReader` once per worker open and bridges `FactSource`
/// inside `visit`.
struct BorrowedFactSource<'a>(
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary returned by NumberedReader::visit
    // ignore: idiomatic.arch/static-domain-interfaces - FactSource is erased across heterogeneous registered languages by NumberedReader::visit
    &'a mut dyn FactSource,
);

impl FactSource for BorrowedFactSource<'_> {
    fn completeness(&self) -> FileCompleteness {
        self.0.completeness()
    }

    fn fill(
        &mut self,
        relation: Relation,
        demand: &Demand,
        words: &mut Dictionary,
        // ignore: idiomatic.arch/no-dyn-trait - FactSource contract boundary
        out: &mut dyn TableFill,
    ) -> FactAnswer {
        self.0.fill(relation, demand, words, out)
    }

    fn fills_are_complete(&mut self) -> FillCompleteness {
        self.0.fills_are_complete()
    }

    fn named(
        &mut self,
        request: NamedRequest<'_, '_>,
        // ignore: idiomatic.arch/no-dyn-trait - FactSource contract boundary
        out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        self.0.named(request, out)
    }

    fn notes(&mut self, tree: &FileTree, bytes: ByteSlice<'_>, out: &mut Bytes) {
        self.0.notes(tree, bytes, out);
    }

    fn render(
        &mut self,
        request: RenderRequest<'_>,
        words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        self.0.render(request, words)
    }
}

/// Reader adapter bridging an opened per-worker [`NumberedReader`] onto [`TypedReader`], retained
/// for the lifetime of the worker across all files it scans.
pub(super) struct WorkerReader<'s> {
    /// Opened per-language reader reused across every file scanned by this worker.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary returned by WalkEngine::open
    // ignore: idiomatic.arch/static-domain-interfaces - NumberedReader is erased across heterogeneous registered languages by WalkEngine::open
    inner: Option<Box<dyn NumberedReader + 's>>,
}

impl TypedReader for WorkerReader<'_> {
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer,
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
pub(super) struct RegisteredWorker<'s, K: Instruments> {
    /// Borrowed scan service receiving each file visit.
    scan: &'s ScanService<SdkScanEnv<K>>,
    /// Retained per-worker language reader.
    reader: WorkerReader<'s>,
}

impl<K: Instruments>
    WholeFileWorker<SdkWorkerStore<K>, LocateService<K>, RequestHosts, SdkProjectPopulation<K>>
    for RegisteredWorker<'_, K>
{
    fn scan<O>(
        &mut self,
        file: WorkerFile<
            '_,
            '_,
            SdkWorkerStore<K>,
            LocateService<K>,
            RequestHosts,
            SdkProjectPopulation<K>,
            O,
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
/// Shares the exact same `Arc<[LanguageConnection]>` slice as the composed `LanguagePortService`,
/// guaranteeing that ordinal indices always agree with registered languages.
#[derive(Clone, Debug)]
pub(super) struct RegisteredOpeners {
    /// Registered language connections indexed by [`LanguageNumber`].
    registered: Arc<[LanguageConnection]>,
}

impl RegisteredOpeners {
    /// Builds an opener registry over the shared registered language connections in ordinal order.
    #[must_use = "pass RegisteredOpeners into ScanParts"]
    pub(super) const fn from_shared(registered: Arc<[LanguageConnection]>) -> Self {
        Self { registered }
    }
}

impl<K: Instruments>
    WholeFileOpeners<
        SdkWorkerStore<K>,
        LocateService<K>,
        RequestHosts,
        SdkProjectPopulation<K>,
        ScanService<SdkScanEnv<K>>,
    > for RegisteredOpeners
{
    type Worker<'s>
        = RegisteredWorker<'s, K>
    where
        Self: 's,
        ScanService<SdkScanEnv<K>>: 's;

    fn open<'s>(
        &'s self,
        number: LanguageNumber,
        scan: &'s ScanService<SdkScanEnv<K>>,
    ) -> Self::Worker<'s> {
        let index = usize::try_from(u32::from(number)).unwrap_or(usize::MAX);
        debug_assert!(
            index < self.registered.len(),
            "claimed language ordinal {} out of bounds for {} registered languages",
            u32::from(number),
            self.registered.len()
        );
        let reader = WorkerReader {
            inner: self
                .registered
                .get(index)
                .map(|connection| connection.walk().open()),
        };
        RegisteredWorker { scan, reader }
    }
}
