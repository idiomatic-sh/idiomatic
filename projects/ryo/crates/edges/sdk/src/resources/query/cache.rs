//! `query cache`: caller-chosen findings stores for [`crate::query::Linter`].
pub use crate::domain::cache::types::PackCacheDirectory;
pub use errors::CacheError;
pub use interface::CacheEntryServicePort;
pub use types::{
    BuildIdentity, CacheBacking, CacheBuild, CacheFailure, CachePersistence, Kept, KeptEntry,
    KeptKey, KeptRecord, KeptScope, PackBuild, PackBuildIdentity, PackCacheLocation,
    PackCachePolicy, SkippedDirectories,
};

pub(crate) mod composition;
pub(crate) mod connections;
pub(crate) mod constants;
mod entry;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schemas;
pub(crate) mod types;

#[cfg(test)]
mod entry_test;

#[cfg(test)]
mod composition_test;
