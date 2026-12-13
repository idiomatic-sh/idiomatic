//! Allocation profiling for the standalone runner. Install the tracking allocator only
//! in the profiling binary. Its headers, realloc copies and observer cost affect timings.
//!
//! Attribute requested bytes to the innermost point on each worker. A block carries its
//! origin group until freed, including after a thread transfer. Retained means live at
//! the end of the pass, not necessarily leaked. Realloc is an allocation followed by a
//! free with both buffers temporarily live. Peaks are over the ordered callback events.

/// Global allocator wrapper for the profiling executable.
pub use tracking_allocator::Allocator as HeapAllocator;

use serde::Serialize;
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{
            AtomicBool, AtomicUsize,
            Ordering::{AcqRel, Acquire, Relaxed, Release},
        },
    },
};
use tracing::{Span, span::EnteredSpan};
use tracing_subscriber::prelude::*;
use tracking_allocator::{
    AllocationGroupId, AllocationGroupToken, AllocationLayer, AllocationRegistry, AllocationTracker,
};

/// Shared totals for one point across every worker in the pass.
#[derive(Debug, Default)]
struct Counters {
    /// Successful allocations attributed to this point.
    allocations: AtomicUsize,
    /// Sum of requested sizes, including released buffers.
    bytes: AtomicUsize,
    /// Requested bytes still held by live blocks.
    live: AtomicUsize,
    /// Highest observed live byte count.
    peak: AtomicUsize,
    /// Blocks freed on a worker other than their origin.
    transfers: AtomicUsize,
    /// Reject reports after an overflow or an unmatched free.
    invalid: AtomicBool,
}

/// The serializable measurements for one point at pass end.
#[derive(Serialize)]
struct Row {
    /// Total number of requested blocks.
    allocations: usize,
    /// Sum of the original allocation sizes.
    allocated_bytes: usize,
    /// Maximum simultaneous live bytes.
    peak_bytes: usize,
    /// Outstanding bytes when the pass was sealed.
    retained_bytes: usize,
    /// Frees observed off the allocating worker.
    cross_thread_frees: usize,
}

/// Immutable metadata looked up by the allocation group stored with a block.
struct Origin {
    /// Process-local identity of the allocating thread.
    worker: usize,
    /// Original pass and point totals, kept alive across late frees.
    counters: Arc<Counters>,
}

/// Group IDs are monotonic. Never recycle one while an old block can be dropped.
/// Keep one small entry per (pass, worker, point), never per allocation or call.
/// Pages are published before the first entry. Allocator callbacks only read them.
type Page = Box<[OnceLock<Origin>]>;
/// Number of allocation group IDs in each lazily allocated page.
const PAGE: usize = 1024;
/// Append-only directory read without allocation or locking by both hooks.
static ORIGINS: [OnceLock<Page>; 1024] = [const { OnceLock::new() }; 1024];

/// Find a registered origin, skipping unmeasured work and observer scopes.
fn origin(group: &AllocationGroupId) -> Option<&'static Origin> {
    if *group == AllocationGroupId::ROOT {
        return None;
    }
    let id = group.as_usize().get();
    ORIGINS.get(id / PAGE)?.get()?.get(id % PAGE)?.get()
}

thread_local! {
    static WORKER: Cell<usize> = const { Cell::new(0) };
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

/// Global listener that only touches atomics and initialized slots.
struct Tracker;

impl AllocationTracker for Tracker {
    fn allocated(&self, _: usize, object_size: usize, _: usize, group_id: AllocationGroupId) {
        if let Some(origin) = origin(&group_id) {
            let counts = &origin.counters;
            let _previous_count = counts.allocations.fetch_add(1, Relaxed);
            let total = counts.bytes.fetch_add(object_size, Relaxed);
            let before = counts.live.fetch_add(object_size, Relaxed);
            if total > usize::MAX - object_size || before > usize::MAX - object_size {
                counts.invalid.store(true, Relaxed);
            }
            let _previous_peak = counts
                .peak
                .fetch_max(before.wrapping_add(object_size), Relaxed);
        }
    }

    fn deallocated(
        &self,
        _: usize,
        object_size: usize,
        _: usize,
        source_group_id: AllocationGroupId,
        _: AllocationGroupId,
    ) {
        if let Some(origin) = origin(&source_group_id) {
            let counts = &origin.counters;
            if counts.live.fetch_sub(object_size, Relaxed) < object_size {
                counts.invalid.store(true, Relaxed);
            }
            if WORKER.try_with(Cell::get).ok() != Some(origin.worker) {
                let _previous_frees = counts.transfers.fetch_add(1, Relaxed);
            }
        }
    }
}

/// Registration runs under the pass lock, never inside a tracker callback.
fn span(counters: Option<Arc<Counters>>) -> Result<Span, String> {
    static NEXT_WORKER: AtomicUsize = AtomicUsize::new(1);
    let token = AllocationGroupToken::register().ok_or("cannot register allocation group")?;
    let id = token.id().as_usize().get();
    let page = ORIGINS
        .get(id / PAGE)
        .ok_or("allocation group capacity exceeded")?;
    if let Some(counters) = counters {
        let worker = WORKER.with(|key| {
            if key.get() == 0 {
                key.set(NEXT_WORKER.fetch_add(1, Relaxed));
            }
            key.get()
        });
        let slots = page.get_or_init(|| std::iter::repeat_with(OnceLock::new).take(PAGE).collect());
        slots
            .get(id % PAGE)
            .ok_or("invalid group slot")?
            .set(Origin { worker, counters })
            .map_err(|_error| "duplicate allocation group")?;
    }
    let span = tracing::info_span!(target: "e2e_heap", parent: None, "scope");
    if span.is_disabled() {
        return Err("allocation span was disabled".into());
    }
    token.attach_to_span(&span);
    Ok(span)
}

/// Reserve the tracing subscriber and confirm the binary installed the allocator.
fn install() -> Result<(), String> {
    let subscriber = tracing_subscriber::registry()
        .with(AllocationLayer::new())
        .with(tracing_subscriber::filter::filter_fn(|meta| {
            meta.target() == "e2e_heap"
        }));
    tracing::subscriber::set_global_default(subscriber).map_err(|error| error.to_string())?;
    AllocationRegistry::set_global_tracker(Tracker).map_err(|error| error.to_string())?;
    AllocationRegistry::enable_tracking();
    // Fail closed if this build omitted the wrapper or installed the wrong subscriber.
    let probe = Arc::new(Counters::default());
    {
        let _scope = span(Some(Arc::clone(&probe)))?.entered();
        drop(std::hint::black_box(Box::new([0_u8; 37])));
    }
    if probe.bytes.load(Relaxed) != 37 || probe.live.load(Relaxed) != 0 {
        return Err("allocation tracker failed its startup check".into());
    }
    Ok(())
}

/// Prevent a second pass from opening until the previous pass seals or drops.
static BUSY: AtomicBool = AtomicBool::new(false);
/// Sentinel distinct from an open scope count.
const SEALED: usize = usize::MAX;

/// One independent measurement interval.
#[derive(Debug)]
struct Pass {
    /// Generation used to invalidate each worker's span cache.
    id: usize,
    /// Resolve a point once for each new worker, outside allocator callbacks.
    points: Mutex<BTreeMap<&'static str, Arc<Counters>>>,
    /// Number of open guards, or the terminal sentinel after snapshot.
    open: AtomicUsize,
    /// Reject a partial profile after a registration or scope error.
    invalid: AtomicBool,
}

impl Drop for Pass {
    fn drop(&mut self) {
        if *self.open.get_mut() != SEALED {
            BUSY.store(false, Release);
        }
    }
}

/// A single profiling pass, shared with its workers.
#[derive(Clone, Debug)]
pub struct Heap(Arc<Pass>);

/// Open an allocation pass. The process must use [`HeapAllocator`] and leave the
/// global tracing subscriber available for this profiler.
///
/// # Errors
///
/// Returns an error if another pass is active or the allocator hooks cannot be installed.
pub fn start() -> Result<Heap, String> {
    static INSTALL: OnceLock<Result<(), String>> = OnceLock::new();
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    INSTALL.get_or_init(install).clone()?;
    let _idle = BUSY
        .compare_exchange(false, true, AcqRel, Acquire)
        .map_err(|_error| {
            AllocationRegistry::untracked(|| "heap pass already active".to_owned())
        })?;
    Ok(Heap(Arc::new(Pass {
        id: NEXT.fetch_add(1, Relaxed),
        points: Mutex::default(),
        open: AtomicUsize::new(0),
        invalid: AtomicBool::new(false),
    })))
}

// Cache each owned tracing span on the allocating worker. No shared subscriber
// extension lock between workers, and no allocation for repeated point entries.
/// Maximum nesting depth, including pauses.
const MAX_DEPTH: usize = 128;

/// Reusable per-thread span state.
#[derive(Default)]
struct Local {
    /// Pass that owns the cached spans.
    pass: usize,
    /// Each point has one worker-specific span. None is reserved for pauses.
    cache: HashMap<Option<&'static str>, Span>,
    /// The actual tracing guards must always pop in reverse order.
    stack: Vec<EnteredSpan>,
}

impl Local {
    /// Warm up on pass changes and enter the requested group.
    fn push(&mut self, pass: &Pass, point: Option<&'static str>) -> Result<usize, String> {
        if self.pass != pass.id {
            self.cache.clear();
            self.pass = pass.id;
            // Warm the subscriber's own stack outside measured scopes. Its Vec
            // growth would otherwise appear as retained memory in a parent.
            let pause = self.lookup(pass, None)?;
            self.stack.reserve(MAX_DEPTH);
            for _ in 0..MAX_DEPTH {
                self.stack.push(pause.clone().entered());
            }
            while self.stack.pop().is_some() {}
        }
        if self.stack.len() >= MAX_DEPTH {
            return Err("allocation scope nesting limit exceeded".into());
        }
        let span = self.lookup(pass, point)?;
        self.stack.push(span.entered());
        Ok(self.stack.len())
    }

    /// Resolve an existing span or install a new group for this worker.
    fn lookup(&mut self, pass: &Pass, point: Option<&'static str>) -> Result<Span, String> {
        if let Some(existing) = self.cache.get(&point) {
            return Ok(existing.clone());
        }
        // Only suppress construction of profiler-owned metadata. A user pause
        // instead enters an uncounted group, so frees of measured objects still run.
        AllocationRegistry::untracked(|| {
            let mut points = pass
                .points
                .lock()
                .map_err(|_error| "heap point registry poisoned")?;
            let counters = point.map(|name| Arc::clone(points.entry(name).or_default()));
            let created = span(counters)?;
            let _previous_span = self.cache.insert(point, created.clone());
            Ok(created)
        })
    }
}

/// A thread-bound scope. Close in reverse order, including during unwinding.
#[derive(Debug)]
#[must_use]
pub struct Guard {
    /// Keep this pass alive while the scope is open.
    pass: Arc<Pass>,
    /// Depth on entry. Zero denotes an inactive guard.
    depth: usize,
    /// Prevent moving a scope to a different thread.
    local: PhantomData<Rc<()>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.depth == 0 {
            return;
        }
        LOCAL.with(|local| {
            let mut local = local.borrow_mut();
            if self.depth != local.stack.len() {
                self.pass.invalid.store(true, Relaxed);
            }
            // Even an invalid caller must unwind the allocator stack in LIFO order.
            drop(local.stack.pop());
        });
        let _depth = self.pass.open.fetch_sub(1, AcqRel);
    }
}

impl Heap {
    /// Attribute allocations on this thread to the named point until the guard drops.
    pub fn enter(&self, point: &'static str) -> Guard {
        self.push(Some(point))
    }

    /// Exclude observer allocations on this thread while continuing to account for frees.
    pub fn pause(&self) -> Guard {
        self.push(None)
    }

    /// Reserve a scope before checking the worker cache.
    fn push(&self, point: Option<&'static str>) -> Guard {
        let pass = &self.0;
        let mut guard = Guard {
            pass: Arc::clone(pass),
            depth: 0,
            local: PhantomData,
        };
        if pass
            .open
            .try_update(AcqRel, Acquire, |n| n.checked_add(1))
            .is_err()
        {
            return guard;
        }
        if let Ok(depth) = LOCAL.with(|local| local.borrow_mut().push(pass, point)) {
            guard.depth = depth;
        } else {
            pass.invalid.store(true, Relaxed);
            let _depth = pass.open.fetch_sub(1, AcqRel);
        }
        guard
    }

    /// After joining workers, seal this pass. A late free still belongs to the
    /// original point and cannot be subtracted from a later pass's counters.
    ///
    /// # Errors
    ///
    /// Rejects live or invalid guards, counter errors and repeated snapshots.
    pub fn snapshot(&self) -> Result<impl Serialize, String> {
        let pass = &self.0;
        let _closed = pass
            .open
            .compare_exchange(0, SEALED, AcqRel, Acquire)
            .map_err(|n| {
                AllocationRegistry::untracked(|| {
                    if n == SEALED {
                        "heap pass already sealed".to_owned()
                    } else {
                        "heap scopes still open".to_owned()
                    }
                })
            })?;
        BUSY.store(false, Release);
        if pass.invalid.load(Acquire) {
            return Err("invalid allocation scope order or capacity exceeded".into());
        }
        let points = pass
            .points
            .lock()
            .map_err(|_error| "heap point registry poisoned")?;
        let mut rows = BTreeMap::new();
        for (&point, counts) in points.iter() {
            if counts.invalid.load(Acquire) {
                return Err(format!("invalid allocation accounting at {point}"));
            }
            let _previous_row = rows.insert(
                point,
                Row {
                    allocations: counts.allocations.load(Relaxed),
                    allocated_bytes: counts.bytes.load(Relaxed),
                    peak_bytes: counts.peak.load(Relaxed),
                    retained_bytes: counts.live.load(Relaxed),
                    cross_thread_frees: counts.transfers.load(Relaxed),
                },
            );
        }
        Ok(rows)
    }
}

#[test]
fn rejects_an_executable_without_the_allocator_wrapper() {
    let error = start().expect_err("the library unit-test binary has no tracking allocator");
    assert_eq!(error, "allocation tracker failed its startup check");
}

#[test]
fn a_stale_worker_cannot_reopen_a_sealed_pass() {
    let stale = Heap(Arc::new(Pass {
        id: 1,
        points: Mutex::default(),
        open: AtomicUsize::new(SEALED),
        invalid: AtomicBool::new(false),
    }));
    let scope = stale.enter("stale");
    let observer = stale.pause();
    assert_eq!(scope.depth, 0);
    assert_eq!(observer.depth, 0);
    assert_eq!(
        stale.snapshot().err().as_deref(),
        Some("heap pass already sealed")
    );
}
