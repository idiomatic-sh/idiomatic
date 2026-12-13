// ignore: idiomatic.arch/idiomatic-rust/variants-benched - manifest_reading adapters are four complementary ecosystem manifest formats (npm/Yarn, pnpm, Bun, tsconfig) composed together, not competing variants of one format
//! Builds the manifest reading adapters, one function each: one for each package manager, and one for the project configuration. A factory
//! builds nothing else, chooses nothing, and is called only by an edge. Workspace candidates are borrowed from each project request.

use super::adapters::bun::adapter::ManifestReadingBunAdapter;
use super::adapters::npm::adapter::ManifestReadingNpmAdapter;
use super::adapters::pnpm::adapter::ManifestReadingPnpmAdapter;
use super::adapters::tsconfig::adapter::ManifestReadingTsconfigAdapter;

/// Bind the npm reader to the linked provider.
#[must_use = "constructs the npm manifest reader"]
pub(crate) fn npm<I, P, C, R>(
    instruments: I,
    packages: P,
    catalogs: C,
    requirements: R,
) -> impl super::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    R: crate::domain::catalogs::interface::ReadRequirements + Send + Sync,
    P: crate::domain::packages::interface::Packages + Send + Sync,
    C: crate::domain::catalogs::interface::Catalogs + Send + Sync,
{
    ManifestReadingNpmAdapter::new(instruments, packages, catalogs, requirements)
}

/// Bind the pnpm reader to the linked provider.
#[must_use = "constructs the pnpm manifest reader"]
pub(crate) fn pnpm<I, P, C>(
    instruments: I,
    packages: P,
    catalogs: C,
) -> impl super::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
    C: crate::domain::catalogs::interface::Catalogs + Send + Sync,
{
    ManifestReadingPnpmAdapter::new(instruments, packages, catalogs)
}

/// Bind the bun reader to the linked provider.
#[must_use = "constructs the bun manifest reader"]
pub(crate) fn bun<I, C>(
    instruments: I,
    catalogs: C,
) -> impl super::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    C: crate::domain::catalogs::interface::Catalogs + Send + Sync,
{
    ManifestReadingBunAdapter::new(instruments, catalogs)
}

/// Bind the tsconfig reader to the linked provider.
#[must_use = "constructs the tsconfig manifest reader"]
pub(crate) fn tsconfig<I, P>(
    instruments: I,
    packages: P,
) -> impl super::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
{
    ManifestReadingTsconfigAdapter::new(instruments, packages)
}
