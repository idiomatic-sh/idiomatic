//! Select expressions share one allocation across plan records.
use super::types::{SelectItem, SharedItems};
use std::sync::Arc;

/// Contiguous storage accepted unchanged from a caller or allocated from owned items.
type SelectionStorage = Arc<[SelectItem]>;

impl From<SelectionStorage> for SharedItems {
    fn from(items: SelectionStorage) -> Self {
        Self(items)
    }
}

impl From<Vec<SelectItem>> for SharedItems {
    fn from(items: Vec<SelectItem>) -> Self {
        Self::from(SelectionStorage::from(items))
    }
}
