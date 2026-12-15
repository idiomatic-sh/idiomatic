//! Match two sorted key streams.
use crate::operator_catalog::collections::operators::ordered_match::types::OrderedKey;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::RowNumber;

/// Pair strictly later rows of each key, consuming each right-side row at most once.
pub(crate) trait OrderedMatchKeysServicePort {
    /// Merge rows in semantic key and signed order, consuming each right-hand row at most once.
    fn merge_keys<K>(
        &self,
        left: &[OrderedKey<K>],
        right: &[OrderedKey<K>],
        emit: impl FnMut(RowNumber, RowNumber),
    ) -> Result<(), OperatorFault>
    where
        K: Ord;
}
