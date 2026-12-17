//! Merge ordered keys, rejecting duplicates before yielding the first pair.
use super::interface::OrderedMatchKeysServicePort;
use super::schema::MergeOutcome;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    OrderedKey, OrderedMatchRows,
};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;

/// Worker-selected merger with one measurement per complete merge.
#[derive(Clone)]
pub(super) struct OrderedMatchKeysService<I> {
    /// Recorder selected at composition.
    kit: I,
}
impl<I: Instruments> OrderedMatchKeysService<I> {
    /// Retain this recorder across input pairs.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}
impl<I: Instruments> OrderedMatchKeysServicePort for OrderedMatchKeysService<I> {
    fn merge_keys<'a, K>(
        &'a self,
        left: &'a [OrderedKey<K>],
        right: &'a [OrderedKey<K>],
    ) -> Result<impl Iterator<Item = OrderedMatchRows> + 'a, OperatorFault>
    where
        K: Ord + 'a,
    {
        let point = concat!(module_path!(), stringify!(::merge_keys)).into();
        let span = self.kit.span(point);
        for side in [right, left] {
            if side.windows(2).any(|pair| {
                matches!(pair, [first, second] if first.key == second.key
                    && first.point.order == second.point.order)
            }) {
                self.kit.outcome(point, MergeOutcome::Failed.into());
                return Err(OperatorFault::DuplicateOrder);
            }
        }
        let mut remaining = right.iter().peekable();
        let mut matches = left.iter().filter_map(move |entry| {
            while remaining
                .next_if(|candidate| {
                    candidate.key < entry.key
                        || (candidate.key == entry.key
                            && candidate.point.order <= entry.point.order)
                })
                .is_some()
            {}
            remaining
                .next_if(|candidate| candidate.key == entry.key)
                .map(|matched| OrderedMatchRows {
                    left: entry.point.row,
                    right: matched.point.row,
                })
        });
        let mut span = Some(span);
        let kit = &self.kit;
        Ok(std::iter::from_fn(move || {
            let pair = matches.next();
            if pair.is_none()
                && let Some(_span) = span.take()
            {
                kit.outcome(point, MergeOutcome::Succeeded.into());
            }
            pair
        }))
    }
}
