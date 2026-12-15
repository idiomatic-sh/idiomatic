//! The types of the `packages` concept: plain data, public fields and derives, with no constructor and no inherent impl.
use crate::domain::dependencies::types::Dependency;
use crate::domain::paths::types::RepoPath;
use crate::domain::rust_targets::types::Library;
use crate::domain::workspaces::types::Reason;
use ryo_language::FileId;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Formatter, Result as FmtResult};

/// A package that belongs to a workspace, each by its manifest, relative to the repository root.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct WorkspacePackageMembership {
    /// The workspace's manifest.
    pub workspace: RepoPath,
    /// The member package's manifest.
    pub package: RepoPath,
}

/// A manifest that cannot be read as Cargo reads it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PackageRefusal {
    /// The manifest, relative to the repository root.
    pub manifest: RepoPath,
    /// Why.
    pub reason: Reason,
}

/// The stage at which a manifest was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    /// The reader could not read the manifest.
    Parse,
    /// The manifest was read and its workspace is not consistent with it.
    Validation,
}

/// A manifest refused, as the relation `manifest_diagnostic` says of it: the file, the stage and what the reader said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Diagnosed {
    /// The manifest, by its place among the files of the run.
    pub file: FileId,
    /// The stage.
    pub stage: Stage,
    /// What the reader said.
    pub reason: Reason,
}

/// What the manifests of a repository declare.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Packages {
    /// Each workspace with its members, in order.
    pub members: Vec<WorkspacePackageMembership>,
    /// Each dependency on a package of the repository, in order.
    pub dependencies: Vec<Dependency>,
    /// The source file of every target Cargo declares for each package, by the directory of the package.
    pub roots: BTreeMap<RepoPath, BTreeSet<RepoPath>>,
    /// The library of each package that has one, by the package's manifest.
    pub libraries: BTreeMap<RepoPath, Library>,
    /// The directories the workspaces write their outputs to: no package holds what lies in them.
    pub outputs: Vec<RepoPath>,
    /// The manifests that could not be read, with why: the others were read.
    pub refused: Vec<PackageRefusal>,
}

/// Why a relation is read only in part, as a sentence a finding shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    /// A manifest was refused.
    Refused {
        /// The manifest.
        manifest: RepoPath,
        /// Why.
        reason: Reason,
    },
    /// A dependency is on a package no workspace holds.
    Unanalyzed {
        /// The depending package's manifest.
        depender: RepoPath,
        /// The manifest of the package depended on.
        target: RepoPath,
    },
}

impl Display for Cause {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Refused { manifest, reason } => {
                write!(f, "`{manifest}` was refused: {reason}")
            }
            Self::Unanalyzed { depender, target } => {
                write!(
                    f,
                    "{depender}: dependency package {target} was not analyzed"
                )
            }
        }
    }
}

/// What the manifests declared, with the files of the manifests they name among the files the run lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Located {
    /// What the manifests declared.
    pub packages: Packages,
    /// Manifest numbers when the request needs membership, dependencies or placement.
    pub listed: Option<BTreeMap<RepoPath, FileId>>,
}

/// Whether the package a dependency is on was read by some workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Analysis {
    /// No workspace that was read holds it: what it declares is missing.
    Unanalyzed,
    /// A workspace that was read holds it.
    Analyzed,
}

/// Reads packages once per round of workspace discovery.
#[derive(Debug)]
pub(crate) struct PackageReader<I, P, W, T, D> {
    /// Path operations selected for the project.
    pub(crate) paths: P,
    /// Workspace membership resolver.
    pub(crate) workspaces: W,
    /// Package target discovery.
    pub(crate) targets: T,
    /// Manifest dependency resolver.
    pub(crate) dependencies: D,
    /// Kit selected at provider construction.
    pub(crate) instruments: I,
}
