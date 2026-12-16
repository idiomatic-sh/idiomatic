//! Enumerate matching slots of one borrowed UTF-8 path.
use super::interface::{CaptureWalkServicePort, CaptureWalkSessionServicePort};
use super::types::{PathFragment, PatternFragment, SlotRange};
use instrumentation::Instruments;
use ryo_table::table::types::Count;

/// The retained worker selection or one active loan issued by it.
#[derive(Clone)]
pub(super) struct CaptureWalkService<State>(State);
impl<I: Instruments> CaptureWalkService<I> {
    /// Install the worker's selections.
    pub(super) const fn new(instruments: I) -> Self {
        Self(instruments)
    }
}
impl<I: Instruments> CaptureWalkServicePort for CaptureWalkService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.0
    }
    type Walk<'a, Visit>
        = CaptureWalkService<PathWalk<'a, I, Visit>>
    where
        Self: 'a,
        Visit: FnMut(&[SlotRange]);
}

/// Traversal state shared by every recursive split of a path.
#[derive(Debug)]
pub(super) struct PathWalk<'a, I, Visit> {
    /// Clock for one complete traversal.
    instruments: &'a I,
    /// The caller may have supplied a nonempty prefix. Only the outer walk is measured.
    initial_depth: Count,
    /// Original path for computing absolute offsets.
    path: PathFragment<'a>,
    /// Characters that an ordinary slot cannot consume.
    separators: PathFragment<'a>,
    /// Active UTF-8 ranges, restored after each split.
    slots: &'a mut Vec<SlotRange>,
    /// Consumer of each complete slot assignment.
    each: Visit,
}

impl<'a, I: Instruments, P: CaptureWalkServicePort<Kit = I>, Visit>
    From<(
        &'a P,
        PathFragment<'a>,
        PathFragment<'a>,
        &'a mut Vec<SlotRange>,
        Visit,
    )> for CaptureWalkService<PathWalk<'a, I, Visit>>
{
    fn from(
        (owner, path, separators, slots, each): (
            &'a P,
            PathFragment<'a>,
            PathFragment<'a>,
            &'a mut Vec<SlotRange>,
            Visit,
        ),
    ) -> Self {
        Self(PathWalk {
            instruments: owner.observer(),
            path,
            separators,
            initial_depth: slots.len().into(),
            slots,
            each,
        })
    }
}

impl<I: Instruments, Visit: FnMut(&[SlotRange])> CaptureWalkSessionServicePort
    for CaptureWalkService<PathWalk<'_, I, Visit>>
{
    fn walk(&mut self, pattern: PatternFragment<'_>, position: Count) {
        let observer = self.0.instruments;
        let outer = self.0.slots.len() == usize::from(self.0.initial_depth);
        let mut visit_path = || {
            let (pattern, sep, whole) = (pattern.0, self.0.separators.0, self.0.path.0);
            let Some(tail) = whole.get(usize::from(position)..) else {
                return;
            };
            let Some(open) = pattern.find('{') else {
                if pattern == tail {
                    (self.0.each)(self.0.slots);
                }
                return;
            };
            let (literal, after_open) = pattern.split_at(open);
            let crosses = after_open
                .strip_prefix('{')
                .is_some_and(|body| body.starts_with('*'));
            let Some(from) = tail.strip_prefix(literal) else {
                return;
            };
            // An open-ended final slot consumes the remaining text.
            let rest = after_open
                .split_once('}')
                .map(|(_, after)| after)
                .unwrap_or_default();
            let start = whole.len() - from.len();
            if !rest.contains('{') {
                let Some(end) = from.len().checked_sub(rest.len()) else {
                    return;
                };
                if end >= 1
                    && let (Some(slot), Some(after)) = (from.get(..end), from.get(end..))
                    && after == rest
                    && (crosses || !slot.chars().any(|ch| sep.contains(ch)))
                {
                    self.0.slots.push(SlotRange(start..start + end));
                    (self.0.each)(self.0.slots);
                    let _slot = self.0.slots.pop();
                }
                return;
            }
            // Each split must be followed by the next literal. Test its first
            // character so overlapping literals and every valid UTF-8 split survive.
            let limit = if crosses || sep.is_empty() {
                from.len()
            } else {
                from.char_indices()
                    .find(|(_, character)| sep.contains(*character))
                    .map_or(from.len(), |(offset, _)| offset)
            };
            let mut visit = |offset: Count| {
                let end = usize::from(offset);
                self.0.slots.push(SlotRange(start..start + end));
                self.walk(PatternFragment(rest), (start + end).into());
                let _slot = self.0.slots.pop();
            };
            if rest.starts_with('{') {
                for (end, _) in from.char_indices().skip(1).take_while(|(i, _)| *i <= limit) {
                    visit(end.into());
                }
                return;
            }
            if let Some(first) = rest.chars().next() {
                for (end, _) in from.match_indices(first).take_while(|(i, _)| *i <= limit) {
                    if end > 0 {
                        visit(end.into());
                    }
                }
            }
        };
        if outer {
            observer.measure_leaf(
                concat!(module_path!(), stringify!(::), stringify!(walk)).into(),
                visit_path,
            );
        } else {
            visit_path();
        }
    }
}
