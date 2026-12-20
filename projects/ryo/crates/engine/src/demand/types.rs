//! A relation and the extent of its declared schema, plus demand cache/refusal maps.
use crate::file_visit::types::{FileDemand, SelectionKey};
use crate::scan::errors::FileRefusal;
use crate::scan::types::HostSource;
use core::ops::{Deref, DerefMut};
use rustc_hash::FxHashMap;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::Count;
use std::collections::BTreeMap;

/// Identifies the relation and its captured width for whole-relation demand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DemandRelation {
    /// Identity within the captured catalog.
    pub target: Relation,
    /// Number of columns to request for a complete fill.
    pub width: Count,
}

/// Per-worker cache of resolved [`FileDemand`] entries keyed by `(language, selection)`.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct FileDemandCache(pub FxHashMap<SelectionKey, FileDemand>);

impl Deref for FileDemandCache {
    type Target = FxHashMap<SelectionKey, FileDemand>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for FileDemandCache {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<FxHashMap<SelectionKey, FileDemand>> for FileDemandCache {
    fn from(value: FxHashMap<SelectionKey, FileDemand>) -> Self {
        Self(value)
    }
}

/// Per-source host refusals retained for demand-time refusal lookup.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostRefusals(pub BTreeMap<HostSource, FileRefusal>);

impl Deref for HostRefusals {
    type Target = BTreeMap<HostSource, FileRefusal>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for HostRefusals {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<HostSource, FileRefusal>> for HostRefusals {
    fn from(value: BTreeMap<HostSource, FileRefusal>) -> Self {
        Self(value)
    }
}

impl FromIterator<(HostSource, FileRefusal)> for HostRefusals {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = (HostSource, FileRefusal)>,
    {
        Self(iter.into_iter().collect())
    }
}
