//! Round-scoped disk corpus adapters, root-accurate missing-contribution lookups, canonical root
//! normalization, and lock-free-during-dispatch [`RootedQuery`] routing.

use crate::domain::cache::types::{KeptRun as _, SharedKeptRun};
use crate::resources::query::cache::composition::canonical_or_lexical;
use core::fmt;
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_engine::MissingContribution;
use ryo_language::{FilePath, ObservedEntryState, RootPath, ToolMessage};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::outbound::corpus::types::{
    CorpusEntry, CorpusInventory, CorpusListing, FileExecutable, FileStat, FileVersion,
    OriginatingRoot, ReadFailure, RootState,
};
use ryo_query::{
    Corpus, CorpusError, CorpusPort, Message, QueryError, QueryReport, QueryRequest,
    SkippedDirectories,
};
use ryo_table::Count;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

/// Maximum number of distinct canonical repository roots retained in one `Linter`'s per-root
/// use-case table so long-lived linters scanning unbounded temporary directories cannot leak memory.
const MAX_RETAINED_ROOTS: usize = 64_usize;

/// Diagnostic used if an inner `QueryUseCase` ever returns fewer answers than requests.
const MISSING_ANSWER_MESSAGE: &str = "query use case returned fewer answers than requests";

/// Factory trait constructing a fresh disk-backed [`CorpusPort`] for a given [`RootPath`].
pub(crate) trait DiskCorpusFactory: Send + Sync {
    /// Concrete disk corpus adapter constructed for one root.
    type Corpus: CorpusPort;

    /// Builds a fresh disk corpus rooted at `root`.
    fn create_corpus(&self, root: RootPath) -> Self::Corpus;
}

/// Builds disk corpus adapters combining every linked language's skipped directories with the
/// caller's cache store skip for each repository root. A fresh adapter is built on every `lint`
/// round so `observe_entry` memoization never goes stale across file creation or deletion.
pub(super) struct SdkDiskCorpusFactory<C, K, F, D> {
    /// Static directory names skipped by the registered languages.
    pub(super) language_skips: Arc<[FilePath]>,
    /// Shared caller cache consulted for root-relative store directory skips.
    pub(super) cache: SharedKeptRun<C>,
    /// Measuring kit forwarded to `ignore` corpus adapters.
    pub(super) kit: K,
    /// Zero-sized builder constructing one concrete disk corpus adapter for a root.
    pub(super) open_corpus: F,
    /// Marker tying the factory to its concrete disk corpus adapter type.
    pub(super) corpus: PhantomData<D>,
}

impl<C, K: Clone, F: Clone, D> Clone for SdkDiskCorpusFactory<C, K, F, D> {
    fn clone(&self) -> Self {
        Self {
            language_skips: Arc::clone(&self.language_skips),
            cache: self.cache.clone(),
            kit: self.kit.clone(),
            open_corpus: self.open_corpus.clone(),
            corpus: PhantomData,
        }
    }
}

impl<C, K, F, D> DiskCorpusFactory for SdkDiskCorpusFactory<C, K, F, D>
where
    C: crate::domain::cache::types::KeptRun,
    K: Instruments,
    F: Fn(RootPath, SkippedDirectories, K) -> D + Send + Sync,
    D: CorpusPort,
{
    type Corpus = D;

    fn create_corpus(&self, root: RootPath) -> Self::Corpus {
        let mut skipped = Vec::with_capacity(self.language_skips.len().saturating_add(1_usize));
        skipped.extend(self.language_skips.iter().cloned());
        skipped.extend(self.cache.skipped(&root).0);
        (self.open_corpus)(root, SkippedDirectories(skipped), self.kit.clone())
    }
}

/// Production builder opening one concrete `ignore` disk corpus adapter for `root`.
pub(super) fn build_ignore_corpus<K>(
    root: RootPath,
    skipped: SkippedDirectories,
    kit: K,
) -> impl CorpusPort
where
    K: Instruments,
{
    ryo_query::outbound::corpus::factory::ignore(root, Vec::new(), skipped, kit)
}

/// Per-root disk [`CorpusPort`] that swaps in a fresh `CorpusIgnoreAdapter` at the start of every
/// `lint` round (preventing stale `observe_entry` memoization across rounds) and clones its `Arc`
/// before any filesystem I/O so no lock is ever held across disk reads or Rayon dispatch.
pub(crate) struct RoundDiskCorpus<F: DiskCorpusFactory> {
    /// Canonical repository root bound to this corpus.
    root: RootPath,
    /// Factory constructing a fresh concrete disk corpus per round.
    open_disk: F,
    /// Active round's disk corpus, replaced on `begin_round()`.
    current: Arc<RwLock<Arc<F::Corpus>>>,
}

impl<F: DiskCorpusFactory> RoundDiskCorpus<F> {
    /// Creates a disk corpus bound to `root` with an initial fresh adapter.
    #[must_use = "pass RoundDiskCorpus into QueryPorts"]
    pub(super) fn new(root: RootPath, open_disk: F) -> Self {
        let initial = Arc::new(open_disk.create_corpus(root.clone()));
        Self {
            root,
            open_disk,
            current: Arc::new(RwLock::new(initial)),
        }
    }

    /// Replaces the active disk corpus with a brand-new adapter so every `lint` round observes
    /// live filesystem creation and deletion with an empty `observe_entry` memo.
    pub(super) fn begin_round(&self) {
        let fresh = Arc::new(self.open_disk.create_corpus(self.root.clone()));
        let mut guard = self.current.write().unwrap_or_else(PoisonError::into_inner);
        *guard = fresh;
    }

    /// Clones the current round's corpus handle and drops the read lock immediately before any I/O.
    fn snapshot(&self) -> Arc<F::Corpus> {
        let guard = self.current.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&guard)
    }
}

impl<F: DiskCorpusFactory + Clone> Clone for RoundDiskCorpus<F> {
    fn clone(&self) -> Self {
        Self {
            root: self.root.clone(),
            open_disk: self.open_disk.clone(),
            current: Arc::clone(&self.current),
        }
    }
}

impl<F: DiskCorpusFactory> fmt::Debug for RoundDiskCorpus<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(RoundDiskCorpus))
            .field(stringify!(root), &self.root)
            .finish_non_exhaustive()
    }
}

impl<F: DiskCorpusFactory> CorpusPort for RoundDiskCorpus<F> {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        let corpus = self.snapshot();
        corpus.inventory(listing)
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let corpus = self.snapshot();
        corpus.read(entry)
    }

    fn root(&self) -> RootState {
        let corpus = self.snapshot();
        corpus.root()
    }

    fn missing_contribution(&self, root: &OriginatingRoot, path: &FilePath) -> ReadFailure {
        let corpus = self.snapshot();
        corpus.missing_contribution(root, path)
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        let corpus = self.snapshot();
        corpus.stat(path)
    }

    fn executable(&self, path: &FilePath) -> Result<FileExecutable, ReadFailure> {
        let corpus = self.snapshot();
        corpus.executable(path)
    }

    fn observe_entry(&self, path: &Path) -> ObservedEntryState {
        let corpus = self.snapshot();
        corpus.observe_entry(path)
    }

    fn observed(&self, visit: impl FnMut(&Path, ObservedEntryState)) {
        let corpus = self.snapshot();
        corpus.observed(visit);
    }
}

/// Root-accurate [`MissingContribution`] resolver that opens a corpus directly for the exact
/// `root` requested by `CrossFileService`, never answering from an unrelated root.
#[derive(Clone)]
pub(crate) struct SdkMissingContribution<F> {
    /// Factory constructing a disk corpus for the originating root.
    open_disk: F,
}

impl<F> SdkMissingContribution<F> {
    /// Wraps `open_disk` as a root-accurate [`MissingContribution`] resolver.
    #[must_use = "pass SdkMissingContribution into CrossFileParts"]
    pub(super) const fn new(open_disk: F) -> Self {
        Self { open_disk }
    }
}

impl<F> fmt::Debug for SdkMissingContribution<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(SdkMissingContribution))
            .finish_non_exhaustive()
    }
}

impl<F: DiskCorpusFactory> MissingContribution for SdkMissingContribution<F> {
    fn missing_contribution(&self, root: &RootPath, path: &FilePath) -> ToolMessage {
        let corpus = self.open_disk.create_corpus(root.clone());
        let originating = OriginatingRoot::from(root.clone());
        let failure = corpus.missing_contribution(&originating, path);
        ToolMessage::from(String::from(failure))
    }
}

/// Canonicalizes a disk request's root path into a stable UTF-8 key so `/r`, `/r/`, `./r`, and
/// symlinked aliases resolve to the same root entry without false splits.
pub(super) fn canonical_root_key(path: &Path) -> Option<RootPath> {
    // Reject non-UTF-8 raw paths up front so `PipelineService` surfaces `PathNotText`.
    let _raw_utf8 = path.to_str()?;
    let normalized = canonical_or_lexical(path)?;
    normalized
        .to_str()
        .map(|text| RootPath::from(text.to_owned()))
}

/// Ordered key wrapper for deterministic root grouping in multi-root disk batches.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OrderedRoot(RootPath);

impl Ord for OrderedRoot {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.0.as_ref().cmp(other.0.as_ref())
    }
}

impl PartialOrd for OrderedRoot {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// One request paired with its original batch position.
struct IndexedSlot {
    /// Original index in the caller's batch.
    index: Count,
    /// Caller request.
    request: QueryRequest,
}

/// Retained per-root query use case paired with its round-scoped disk corpus.
pub(super) struct RootEntry<U, F: DiskCorpusFactory> {
    /// Query use case bound to this canonical root (preserving its `SessionCache` across rounds).
    pub(super) use_case: U,
    /// Round-scoped disk corpus refreshed at the start of every `lint` call.
    pub(super) corpus: RoundDiskCorpus<F>,
}

/// Bounded map of canonical root keys to retained [`RootEntry`] handles.
struct RootTable<U, F: DiskCorpusFactory> {
    /// Entries keyed by canonical root path.
    entries: BTreeMap<OrderedRoot, Arc<RootEntry<U, F>>>,
    /// Insertion order for bounded eviction past [`MAX_RETAINED_ROOTS`].
    order: VecDeque<OrderedRoot>,
}

impl<U, F: DiskCorpusFactory> Default for RootTable<U, F> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            order: VecDeque::new(),
        }
    }
}

/// Lock-free-during-dispatch root router for `Linter`.
///
/// - Never holds a mutex across `QueryUseCase::query` or Rayon worker dispatch (safe for
///   concurrent threads and nested calls from inside a shared Rayon pool).
/// - Refreshes the target root's `RoundDiskCorpus` on every `lint` round (B1).
/// - Canonicalizes root spellings so equivalent paths share one crossing (B2).
/// - Never shifts or drops answers via `.flatten()`.
/// - Enforces REQ-SDK-9 when the cache reports `CacheError::Unidentified`.
pub(super) struct RootedQuery<G, U, B, F, C>
where
    F: DiskCorpusFactory,
{
    /// Dedicated use case for `Corpus::Given`-only batches (zero disk corpus work).
    given_use_case: G,
    /// Lightweight builder creating one `RootEntry` from shared `Arc`-backed services.
    build_root: B,
    /// Bounded table of per-root use cases (locked only for nanoseconds during lookup/insert).
    roots: Mutex<RootTable<U, F>>,
    /// Shared cache handle inspected for `CacheError::Unidentified` (REQ-SDK-9).
    cache: SharedKeptRun<C>,
}

impl<G, U, B, F, C> fmt::Debug for RootedQuery<G, U, B, F, C>
where
    F: DiskCorpusFactory,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(RootedQuery))
            .finish_non_exhaustive()
    }
}

impl<G, U, B, F, C> RootedQuery<G, U, B, F, C>
where
    F: DiskCorpusFactory,
    B: Fn(RootPath) -> RootEntry<U, F> + Send + Sync,
{
    /// Builds a [`RootedQuery`] over its given-only use case, per-root builder, and cache handle.
    #[must_use = "wrap RootedQuery in Measured before placing inside Linter"]
    pub(super) fn new(given_use_case: G, build_root: B, cache: SharedKeptRun<C>) -> Self {
        Self {
            given_use_case,
            build_root,
            roots: Mutex::new(RootTable::default()),
            cache,
        }
    }

    /// Looks up or constructs the retained [`RootEntry`] for `root` without holding any lock
    /// during query execution.
    fn entry_for_root(&self, root: RootPath) -> Arc<RootEntry<U, F>> {
        let key = OrderedRoot(root.clone());
        {
            let guard = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(existing) = guard.entries.get(&key) {
                return Arc::clone(existing);
            }
        }
        let created = Arc::new((self.build_root)(root));
        let mut guard = self.roots.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = guard.entries.get(&key) {
            return Arc::clone(existing);
        }
        if guard.entries.len() >= MAX_RETAINED_ROOTS
            && let Some(oldest) = guard.order.pop_front()
        {
            let _evicted = guard.entries.remove(&oldest);
        }
        let _prev = guard.entries.insert(key.clone(), Arc::clone(&created));
        guard.order.push_back(key);
        created
    }

    /// Applies REQ-SDK-9: if the store failed build identification (`CacheError::Unidentified`),
    /// every runnable request that reached open receives `QueryError::Execution` with the store's
    /// error text, while earlier walk/path refusals (`PathNotText`, `Io(Corpus)`) stay unchanged.
    fn apply_unidentified_policy(
        &self,
        answers: Vec<Result<QueryReport, QueryError>>,
    ) -> Vec<Result<QueryReport, QueryError>> {
        let Some(reason) = self.cache.unidentified_reason() else {
            return answers;
        };
        answers
            .into_iter()
            .map(|answer| match answer {
                Err(
                    err @ (QueryError::PathNotText { .. }
                    | QueryError::Io {
                        what: ryo_query::Port::Corpus,
                        ..
                    }),
                ) => Err(err),
                Ok(_) | Err(_) => Err(QueryError::Execution {
                    reason: Message::from(reason),
                }),
            })
            .collect()
    }
}

/// Writes `answers` into their original `scattered` positions without dropping or shifting slots.
fn scatter_answers(
    scattered: &mut [Option<Result<QueryReport, QueryError>>],
    indices: &[Count],
    answers: Vec<Result<QueryReport, QueryError>>,
) {
    debug_assert_eq!(
        answers.len(),
        indices.len(),
        "inner QueryUseCase returned {} answers for {} requests",
        answers.len(),
        indices.len()
    );
    for (idx, answer) in indices.iter().zip(answers) {
        if let Some(cell) = scattered.get_mut(usize::from(*idx)) {
            *cell = Some(answer);
        }
    }
}

impl<G, U, B, F, C> QueryUseCase for RootedQuery<G, U, B, F, C>
where
    G: QueryUseCase,
    U: QueryUseCase,
    B: Fn(RootPath) -> RootEntry<U, F> + Send + Sync,
    F: DiskCorpusFactory,
    C: Send + Sync,
{
    fn query(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        let mut distinct_roots: Vec<RootPath> = Vec::new();
        for request in &requests {
            if matches!(request.corpus, Corpus::Disk(_))
                && let Some(candidate) = canonical_root_key(&request.root)
                && !distinct_roots.contains(&candidate)
            {
                distinct_roots.push(candidate);
            }
        }

        if distinct_roots.is_empty() {
            let answers = self.given_use_case.query(requests);
            return self.apply_unidentified_policy(answers);
        }

        if let [only_root] = distinct_roots.as_slice() {
            let entry = self.entry_for_root(only_root.clone());
            entry.corpus.begin_round();
            let answers = entry.use_case.query(requests);
            return self.apply_unidentified_policy(answers);
        }

        let total = requests.len();
        let mut by_root: BTreeMap<OrderedRoot, Vec<IndexedSlot>> = BTreeMap::new();
        let mut non_disk: Vec<IndexedSlot> = Vec::new();
        for (idx, request) in requests.into_iter().enumerate() {
            let slot = IndexedSlot {
                index: Count::from(idx),
                request,
            };
            if matches!(slot.request.corpus, Corpus::Disk(_))
                && let Some(root_key) = canonical_root_key(&slot.request.root)
            {
                by_root.entry(OrderedRoot(root_key)).or_default().push(slot);
            } else {
                non_disk.push(slot);
            }
        }

        let mut scattered: Vec<Option<Result<QueryReport, QueryError>>> =
            std::iter::repeat_with(|| None).take(total).collect();

        if !non_disk.is_empty() {
            let (indices, batch): (Vec<Count>, Vec<QueryRequest>) = non_disk
                .into_iter()
                .map(|slot| (slot.index, slot.request))
                .unzip();
            let answers = self.given_use_case.query(batch);
            scatter_answers(&mut scattered, &indices, answers);
        }

        for (OrderedRoot(root), slots) in by_root {
            let entry = self.entry_for_root(root);
            entry.corpus.begin_round();
            let (indices, batch): (Vec<Count>, Vec<QueryRequest>) = slots
                .into_iter()
                .map(|slot| (slot.index, slot.request))
                .unzip();
            let answers = entry.use_case.query(batch);
            scatter_answers(&mut scattered, &indices, answers);
        }

        let collected: Vec<Result<QueryReport, QueryError>> = scattered
            .into_iter()
            .map(|slot| {
                slot.unwrap_or_else(|| {
                    Err(QueryError::Execution {
                        reason: Message::from(MISSING_ANSWER_MESSAGE),
                    })
                })
            })
            .collect();
        self.apply_unidentified_policy(collected)
    }
}
