//! Allocation profiling for the standalone runner. Install the tracking allocator only
//! in the profiling binary. Its headers, realloc copies and observer cost affect timings.
//!
//! Attribute requested bytes to the innermost point on each worker. A block carries its
//! origin group until freed, including after a thread transfer. Retained means live at
//! the end of the pass, not necessarily leaked. Realloc is an allocation followed by a
//! free with both buffers temporarily live. Peaks are over the ordered callback events.

#![forbid(unsafe_code)]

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

#[derive(Default)]
struct Counters {
    allocations: AtomicUsize,
    bytes: AtomicUsize,
    live: AtomicUsize,
    peak: AtomicUsize,
    transfers: AtomicUsize,
    invalid: AtomicBool,
}

#[derive(Serialize)]
struct Row {
    allocations: usize,
    allocated_bytes: usize,
    peak_bytes: usize,
    retained_bytes: usize,
    cross_thread_frees: usize,
}

struct Origin {
    worker: usize,
    counters: Arc<Counters>,
}

// Group IDs are monotonic. Never recycle one while an old block can be dropped.
// Keep one small entry per (pass, worker, point), never per allocation or call.
// Pages are published before the first entry. Allocator callbacks only read them.
type Page = Box<[OnceLock<Origin>]>;
const PAGE: usize = 1024;
static ORIGINS: [OnceLock<Page>; 1024] = [const { OnceLock::new() }; 1024];

fn origin(group: AllocationGroupId) -> Option<&'static Origin> {
    if group == AllocationGroupId::ROOT {
        return None;
    }
    let id = group.as_usize().get();
    ORIGINS.get(id / PAGE)?.get()?[id % PAGE].get()
}

thread_local! {
    static WORKER: Cell<usize> = const { Cell::new(0) };
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

struct Tracker;

impl AllocationTracker for Tracker {
    fn allocated(&self, _: usize, size: usize, _: usize, group: AllocationGroupId) {
        if let Some(origin) = origin(group) {
            let c = &origin.counters;
            c.allocations.fetch_add(1, Relaxed);
            let total = c.bytes.fetch_add(size, Relaxed);
            let before = c.live.fetch_add(size, Relaxed);
            if total > usize::MAX - size || before > usize::MAX - size {
                c.invalid.store(true, Relaxed);
            }
            c.peak.fetch_max(before.wrapping_add(size), Relaxed);
        }
    }

    fn deallocated(
        &self,
        _: usize,
        size: usize,
        _: usize,
        source: AllocationGroupId,
        _: AllocationGroupId,
    ) {
        if let Some(origin) = origin(source) {
            let c = &origin.counters;
            if c.live.fetch_sub(size, Relaxed) < size {
                c.invalid.store(true, Relaxed);
            }
            if WORKER.try_with(Cell::get).ok() != Some(origin.worker) {
                c.transfers.fetch_add(1, Relaxed);
            }
        }
    }
}

// Registration runs under the pass lock, never inside a tracker callback.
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
        let slots = page.get_or_init(|| (0..PAGE).map(|_| OnceLock::new()).collect());
        slots[id % PAGE]
            .set(Origin { worker, counters })
            .map_err(|_| "duplicate allocation group")?;
    }
    let span = tracing::info_span!(target: "e2e_heap", parent: None, "scope");
    if span.is_disabled() {
        return Err("allocation span was disabled".into());
    }
    token.attach_to_span(&span);
    Ok(span)
}

fn install() -> Result<(), String> {
    let subscriber = tracing_subscriber::registry()
        .with(AllocationLayer::new())
        .with(tracing_subscriber::filter::filter_fn(|meta| {
            meta.target() == "e2e_heap"
        }));
    tracing::subscriber::set_global_default(subscriber).map_err(|e| e.to_string())?;
    AllocationRegistry::set_global_tracker(Tracker).map_err(|e| e.to_string())?;
    AllocationRegistry::enable_tracking();
    // Fail closed if this build omitted the wrapper or installed the wrong subscriber.
    let probe = Arc::new(Counters::default());
    {
        let _scope = span(Some(probe.clone()))?.entered();
        drop(std::hint::black_box(Box::new([0_u8; 37])));
    }
    if probe.bytes.load(Relaxed) != 37 || probe.live.load(Relaxed) != 0 {
        return Err("allocation tracker failed its startup check".into());
    }
    Ok(())
}

static BUSY: AtomicBool = AtomicBool::new(false);
const SEALED: usize = usize::MAX;

struct Pass {
    id: usize,
    points: Mutex<BTreeMap<&'static str, Arc<Counters>>>,
    open: AtomicUsize,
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
#[derive(Clone)]
pub(crate) struct Heap(Arc<Pass>);

pub(crate) fn start() -> Result<Heap, String> {
    static INSTALL: OnceLock<Result<(), String>> = OnceLock::new();
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    INSTALL.get_or_init(install).clone()?;
    BUSY.compare_exchange(false, true, AcqRel, Acquire)
        .map_err(|_| AllocationRegistry::untracked(|| "heap pass already active".to_owned()))?;
    Ok(Heap(Arc::new(Pass {
        id: NEXT.fetch_add(1, Relaxed),
        points: Mutex::default(),
        open: AtomicUsize::new(0),
        invalid: AtomicBool::new(false),
    })))
}

// Cache each owned tracing span on the allocating worker. No shared subscriber
// extension lock between workers, and no allocation for repeated point entries.
const MAX_DEPTH: usize = 128;

#[derive(Default)]
struct Local {
    pass: usize,
    cache: HashMap<Option<&'static str>, Span>,
    stack: Vec<EnteredSpan>,
}

impl Local {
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
                .map_err(|_| "heap point registry poisoned")?;
            let counters = point.map(|p| points.entry(p).or_default().clone());
            let created = span(counters)?;
            self.cache.insert(point, created.clone());
            Ok(created)
        })
    }
}

/// A thread-bound scope. Close in reverse order, including during unwinding.
pub(crate) struct Guard {
    pass: Arc<Pass>,
    depth: usize,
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
            local.stack.pop();
        });
        self.pass.open.fetch_sub(1, AcqRel);
    }
}

impl Heap {
    pub(crate) fn enter(&self, point: &'static str) -> Guard {
        self.push(Some(point))
    }

    pub(crate) fn pause(&self) -> Guard {
        self.push(None)
    }

    fn push(&self, point: Option<&'static str>) -> Guard {
        let pass = &self.0;
        let mut guard = Guard {
            pass: pass.clone(),
            depth: 0,
            local: PhantomData,
        };
        if pass
            .open
            .fetch_update(AcqRel, Acquire, |n| n.checked_add(1))
            .is_err()
        {
            return guard;
        }
        match LOCAL.with(|local| local.borrow_mut().push(pass, point)) {
            Ok(depth) => guard.depth = depth,
            Err(_) => {
                pass.invalid.store(true, Relaxed);
                pass.open.fetch_sub(1, AcqRel);
            }
        }
        guard
    }

    /// After joining workers, seal this pass. A late free still belongs to the
    /// original point and cannot be subtracted from a later pass's counters.
    pub(crate) fn snapshot(&self) -> Result<impl Serialize, String> {
        let pass = &self.0;
        pass.open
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
            .map_err(|_| "heap point registry poisoned")?;
        let mut rows = BTreeMap::new();
        for (&point, c) in points.iter() {
            if c.invalid.load(Acquire) {
                return Err(format!("invalid allocation accounting at {point}"));
            }
            rows.insert(
                point,
                Row {
                    allocations: c.allocations.load(Relaxed),
                    allocated_bytes: c.bytes.load(Relaxed),
                    peak_bytes: c.peak.load(Relaxed),
                    retained_bytes: c.live.load(Relaxed),
                    cross_thread_frees: c.transfers.load(Relaxed),
                },
            );
        }
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::{hint::black_box, thread};

    fn finish(heap: &Heap) -> Value {
        serde_json::to_value(heap.snapshot().unwrap()).unwrap()
    }

    // A process has one global allocator and one profiling pass at a time.
    #[test]
    fn allocation_ownership_and_pass_isolation() {
        let prior = black_box(vec![1_u8; 321]);
        let first = start().unwrap();
        assert!(start().is_err());
        let retained;
        let sent;
        {
            let _outer = first.enter("caller");
            assert!(first.snapshot().is_err());
            assert!(start().is_err());
            drop(prior);
            sent = black_box(vec![1_u8; 301]);
            {
                let _child = first.enter("child");
                let mut v = black_box(vec![2_u8; 1000]);
                v.reserve_exact(1000);
                let _pause = first.pause();

                drop(black_box(vec![0_u8; 7000]));
                drop(v);
            }
            retained = black_box(vec![3_u8; 51]);
        }
        let worker = first.clone();
        thread::spawn(move || {
            let _point = worker.enter("sink");
            drop(sent);
        })
        .join()
        .unwrap();
        let result = finish(&first);
        assert_eq!(
            result["caller"],
            json!({
                "allocations": 2, "allocated_bytes": 352, "peak_bytes": 352,
                "retained_bytes": 51, "cross_thread_frees": 1,
            })
        );
        assert_eq!(
            result["child"],
            json!({
                "allocations": 2, "allocated_bytes": 3000, "peak_bytes": 3000,
                "retained_bytes": 0, "cross_thread_frees": 0,
            })
        );
        assert_eq!(result["sink"]["allocations"], 0);
        assert!(first.snapshot().is_err());

        let second = start().unwrap();
        {
            let _scope = second.enter("caller");
            drop(retained);
            let _nested = second.enter("caller");
            drop(black_box(vec![0_u8; 11]));
        }
        drop(first);
        assert!(start().is_err());
        let result = finish(&second);
        assert_eq!(result["caller"]["allocated_bytes"], 11);
        assert_eq!(result["caller"]["retained_bytes"], 0);

        let parallel = start().unwrap();
        let barrier = Arc::new(std::sync::Barrier::new(4));
        thread::scope(|scope| {
            for _ in 0..4 {
                let worker = parallel.clone();
                let ready = barrier.clone();
                scope.spawn(move || {
                    let data = {
                        let _point = worker.enter("shared");
                        black_box(vec![0_u8; 128])
                    };
                    ready.wait();
                    drop(data);
                });
            }
        });
        let result = finish(&parallel);
        assert_eq!(
            result["shared"],
            json!({
                "allocations": 4, "allocated_bytes": 512, "peak_bytes": 512,
                "retained_bytes": 0, "cross_thread_frees": 0,
            })
        );

        let deep = start().unwrap();
        let mut guards = Vec::with_capacity(MAX_DEPTH);
        for _ in 0..MAX_DEPTH {
            guards.push(deep.enter("reentrant"));
        }
        while guards.pop().is_some() {}
        assert_eq!(finish(&deep)["reentrant"]["allocations"], 0);

        let bad = start().unwrap();
        let a = bad.enter("outer");
        let b = bad.enter("inner");
        drop(a);
        drop(b);
        assert!(bad.snapshot().is_err());
        let next = start().unwrap();
        drop(next.enter("ok"));
        assert_eq!(finish(&next)["ok"]["allocations"], 0);
    }
}
