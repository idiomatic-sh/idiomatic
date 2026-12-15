//! Per-worker language opener registry bridging heterogeneous registered languages onto
//! `ryo_engine`'s `WholeFileOpeners`.

use ryo_engine::{
    CrossFileSink, FileAnswers, JobRules, Scan, ScanFile, ScanInputs, ScanResult, ScanWorkers,
    WholeFileOpeners,
};
use ryo_language::{
    FileProject, LanguageNumber, LanguagePort, NumberedConsumer, NumberedReader, Symbols,
    TypedReader, VisitRequest, WalkError,
};
use ryo_table::tables::types::WorkerShare;
use ryo_tree::FileTree;
use std::sync::Arc;

/// Shareable wrapper around a composed [`Scan`] service so both `PipelineParts` and `RowsPorts`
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
            consume.consume(file, syms);
        })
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

impl<L: LanguagePort> WholeFileOpeners for RegisteredOpeners<L> {
    type Instruments = L::Instruments;
    type Reader<'s>
        = WorkerReader<'s, L::Instruments>
    where
        Self: 's;
    fn open(&self, number: LanguageNumber) -> Self::Reader<'_> {
        let index = usize::try_from(u32::from(number)).unwrap_or(usize::MAX);
        let connections = self.registered.connections();
        debug_assert!(
            index < connections.len(),
            "claimed language ordinal {} out of bounds for {} registered languages",
            u32::from(number),
            connections.len()
        );
        WorkerReader {
            inner: connections
                .get(index)
                .map(|connection| connection.walk().open()),
        }
    }
}
