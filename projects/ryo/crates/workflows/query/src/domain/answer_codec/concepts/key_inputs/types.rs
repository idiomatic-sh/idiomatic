//! Pure domain projection types for hashing project-authority and corpus-mode scope inputs.

use crate::domain::answer_codec::types::EncodedPayload;
use ryo_language::author::types::{FilePath, GivenProjectInventory, ProjectSearchScope};

/// Pure domain mirror of repository authority inputs hashed into a scope key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProjectRepositoryKey {
    /// Follow corpus authority.
    FromCorpus,
    /// Consult only supplied project evidence.
    Given,
    /// Physical disk root bytes (platform-encoded path bytes).
    Disk(EncodedPayload),
}

/// Pure domain mirror of closed contribution inventory hashed into a scope key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ClosedInventoryKey<'a> {
    /// Follow corpus inventory.
    FromCorpus,
    /// Explicit caller-supplied path list.
    Listed(&'a [FilePath]),
}

/// Pure domain tag distinguishing corpus backing modes in the scope key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CorpusModeKey {
    /// In-memory given sources only.
    Given,
    /// Disk walk over root.
    DiskWalked,
    /// Explicit caller-listed disk paths.
    DiskListed,
}

/// Borrowed project-context and corpus-mode inputs framed into `ScopeKeySeed::project_digest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectKeyInputs<'a> {
    /// Repository authority source.
    pub repository: ProjectRepositoryKey,
    /// Closed inventory source.
    pub inventory: ClosedInventoryKey<'a>,
    /// Supplied project entry states and completeness claim.
    pub given_project_inventory: &'a GivenProjectInventory,
    /// Declared or undeclared project search roots.
    pub project_search_scope: &'a ProjectSearchScope,
    /// Corpus backing mode.
    pub corpus_mode: CorpusModeKey,
}
