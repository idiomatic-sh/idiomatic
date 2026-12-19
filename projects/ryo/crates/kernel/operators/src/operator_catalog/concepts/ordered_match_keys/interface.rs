//! Match two sorted key streams.
use crate::operator_catalog::collections::operators::ordered_match::types::{
    OrderedKey, OrderedMatchRows,
};
use crate::operator_catalog::errors::OperatorFault;

/// Pair strictly later rows of each key, consuming each right-side row at most once.
pub trait OrderedMatchKeysServicePort {
    /// Validate both streams and return matches in left-hand traversal order.
    ///
    /// # Errors
    /// Rejects duplicate positions within a key on either input before yielding any matches.
    fn merge_keys<'a, K>(
        &'a self,
        left: &'a [OrderedKey<K>],
        right: &'a [OrderedKey<K>],
    ) -> Result<impl Iterator<Item = OrderedMatchRows> + 'a, OperatorFault>
    where
        K: Ord + 'a;
}
