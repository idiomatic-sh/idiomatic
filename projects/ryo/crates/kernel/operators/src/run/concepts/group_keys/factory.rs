//! Borrow one projection from an already configured grouping worker.
use super::interface::GroupKeysServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort;

/// Open the given columns in projection order and retain the selected policy.
pub fn new<'a, G, C>(groups: &'a G, columns: &'a [C]) -> impl GroupKeysServicePort + 'a
where
    G: RowGroupsServicePort,
    C: ColumnReadServicePort,
{
    G::Keys::from((groups, columns))
}
