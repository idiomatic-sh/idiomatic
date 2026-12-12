// ignore: idiomatic.arch/idiomatic-rust/variants-benched - manifest_reading adapters are four complementary ecosystem manifest formats (npm/Yarn, pnpm, Bun, tsconfig) composed together, not competing variants of one format
//! Builds the manifest reading adapters, one function each: one for each package manager, and one for the project configuration. A factory
//! builds nothing else, chooses nothing, and is called only by an edge. The adapters whose member globs select among the repository's
//! manifests are built for each run, over that run's.

use super::adapters::bun::adapter::ManifestReadingBunAdapter;
use super::adapters::npm::adapter::ManifestReadingNpmAdapter;
use super::adapters::pnpm::adapter::ManifestReadingPnpmAdapter;
use super::adapters::tsconfig::adapter::ManifestReadingTsconfigAdapter;
use ryo_language::FilePath;

/// The adapter for npm, and Yarn, which writes package manifests alike, over the manifests of the run: what its workspace globs select
/// from.
#[must_use = "constructs the npm/Yarn manifest reader"]
pub(crate) fn npm<I>(
    instruments: I,
    candidates: Vec<FilePath>,
) -> impl super::interface::ManifestReadingPort
where
    I: ryo_language::Instruments,
{
    ManifestReadingNpmAdapter::new(instruments, candidates)
}

/// The adapter for pnpm workspaces, over the manifests of the run: what its package globs select from.
#[must_use = "constructs the pnpm workspace manifest reader"]
pub(crate) fn pnpm<I>(
    instruments: I,
    candidates: Vec<FilePath>,
) -> impl super::interface::ManifestReadingPort
where
    I: ryo_language::Instruments,
{
    ManifestReadingPnpmAdapter::new(instruments, candidates)
}

/// The adapter for Bun catalogs.
#[must_use = "constructs the Bun catalog manifest reader"]
pub(crate) fn bun<I>(instruments: I) -> impl super::interface::ManifestReadingPort
where
    I: ryo_language::Instruments,
{
    ManifestReadingBunAdapter { instruments }
}

/// The adapter for TypeScript project configuration.
#[must_use = "constructs the tsconfig manifest reader"]
pub(crate) fn tsconfig<I>(instruments: I) -> impl super::interface::ManifestReadingPort
where
    I: ryo_language::Instruments,
{
    ManifestReadingTsconfigAdapter { instruments }
}
