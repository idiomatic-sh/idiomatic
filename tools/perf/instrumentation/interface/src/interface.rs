use crate::{MeasurementCount, OutcomeName, PointName};
use std::iter::FusedIterator;
use std::marker::PhantomData;
use std::panic::Location;

struct Span<'a, I: Instruments> {
    instruments: &'a I,
    start: Option<I::Start>,
    // Even adapters with Send tokens must close on the opening thread.
    thread_bound: PhantomData<*const ()>,
}

impl<I: Instruments> Drop for Span<'_, I> {
    #[inline]
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            self.instruments.leave(start, &[]);
        }
    }
}

/// A point bound to the production site that creates a measured iterator.
/// The site is recorded by [`Instruments::measure_pulls`] before any pulls.
///
/// ```compile_fail,E0451
/// use instrumentation::{PullPoint, point_literal};
/// let point = PullPoint {
///     name: point_literal(b"read"),
///     location: std::panic::Location::caller(),
/// };
/// ```
#[derive(Clone, Copy, Debug)]
pub struct PullPoint {
    name: PointName,
    location: &'static Location<'static>,
}

impl PullPoint {
    /// The selected measurement name.
    #[must_use]
    pub const fn name(self) -> PointName {
        self.name
    }

    /// The call site that bound the source and point.
    #[must_use]
    pub const fn location(self) -> &'static Location<'static> {
        self.location
    }
}

struct Pulls<'a, I, S> {
    instruments: &'a I,
    point: PullPoint,
    source: S,
}

impl<I: Instruments, S: Iterator> Iterator for Pulls<'_, I, S> {
    type Item = S::Item;

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.source.size_hint()
    }

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let _span = Span {
            instruments: self.instruments,
            start: Some(self.instruments.enter_pull(self.point)),
            thread_bound: PhantomData,
        };
        self.source.next()
    }
}

/// Observes an operation through an adapter selected by its caller.
pub trait Instruments: Clone + Send + Sync + 'static {
    /// State returned by an entry and consumed by its corresponding exit.
    type Start;

    /// Compile event counting out of unobserved traversals.
    const COUNTS: bool = true;

    /// Open the named span on the current thread.
    #[track_caller]
    fn enter(&self, point: PointName) -> Self::Start;

    /// Open the span for one source pull. Observers recording source locations
    /// use [`PullPoint::location`] to attribute it to the iterator's producer.
    #[inline]
    fn enter_pull(&self, point: PullPoint) -> Self::Start {
        self.enter(point.name())
    }

    /// Time each source pull, including the first `None`. No call occurs
    /// until the consumer requests an item. The span ends before control
    /// returns to the consumer, including when the source unwinds.
    #[track_caller]
    #[inline]
    fn measure_pulls<S>(&self, point: PointName, source: S) -> impl FusedIterator<Item = S::Item>
    where
        S: Iterator,
    {
        Pulls {
            instruments: self,
            point: PullPoint {
                name: point,
                location: Location::caller(),
            },
            source,
        }
        .fuse()
    }

    /// Open a span now and close it without counts when the guard drops, even on unwind.
    /// Keep guards on the opening thread and drop nested guards in reverse order.
    /// Drop any iterator that owns a guard before leaving its enclosing span.
    /// Closing a span during unwinding reports the call without a success or failure outcome.
    ///
    /// ```
    /// use instrumentation::{Instruments, Off, point_literal};
    /// let guard = Off.span(point_literal(b"scan"));
    /// drop(guard);
    /// ```
    ///
    /// ```compile_fail,E0277
    /// use instrumentation::{Instruments, Off, point_literal};
    /// let guard = Off.span(point_literal(b"scan"));
    /// std::thread::spawn(move || drop(guard));
    /// ```
    #[must_use = "keep the guard alive for the duration of the span"]
    #[track_caller]
    #[inline]
    fn span(&self, point: PointName) -> impl Drop + '_ {
        Span {
            instruments: self,
            start: Some(self.enter(point)),
            thread_bound: PhantomData,
        }
    }

    /// Measure a synchronous operation with no additional counters at its production call site.
    #[track_caller]
    #[inline]
    fn measure<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.measure_with_counts(point, &[], operation)
    }

    /// Measure one component dispatched by a lending callback, including its child work.
    /// A recorder can distinguish this dispatch from ordinary spans before or inside the callback.
    #[track_caller]
    #[inline]
    fn measure_component<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        self.measure_with_counts(point, counts, operation)
    }

    /// Run a fine-grained operation that only an explicitly interested observer should time.
    ///
    /// A shared outer measurement can include millions of such calls. By default the
    /// operation runs once without opening a span. An observer can override this method
    /// to measure selected calls at the original caller's source location.
    #[track_caller]
    #[inline]
    fn measure_leaf<T>(&self, _point: PointName, operation: impl FnOnce() -> T) -> T {
        operation()
    }

    /// Run a leaf with caller-supplied counts. Only opt-in profilers observe it.
    /// Ordinary recorders and disabled instruments call the operation directly.
    #[track_caller]
    #[inline]
    fn measure_leaf_with_counts<T>(
        &self,
        _point: PointName,
        _counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        operation()
    }

    /// Measure a fallible call and report one `Succeeded` or `Failed` outcome.
    ///
    /// # Errors
    /// Returns the original error when the operation fails.
    #[track_caller]
    #[inline]
    fn measure_result<T, E>(
        &self,
        point: PointName,
        operation: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        self.measure(point, || {
            let result = operation();
            self.outcome(
                point,
                if result.is_ok() {
                    const { crate::outcome_literal(b"Succeeded") }
                } else {
                    const { crate::outcome_literal(b"Failed") }
                },
            );
            result
        })
    }

    /// Measure a synchronous operation with counters known at its production call site.
    #[track_caller]
    #[inline]
    fn measure_with_counts<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        let start = self.enter(point);
        let result = operation();
        self.leave(start, counts);
        result
    }

    /// Close the most recently opened span on its originating thread.
    ///
    /// Names distinguish the counts. An empty slice reports no counts. A named zero is an observation.
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]);

    /// Record one occurrence of the named outcome at a point.
    fn outcome(&self, point: PointName, outcome: OutcomeName);

    /// Monotonic timestamp in nanoseconds for granular breakdown timing (returns `0` when unmeasured).
    #[inline]
    fn now_ns(&self) -> u64 {
        0
    }
}
