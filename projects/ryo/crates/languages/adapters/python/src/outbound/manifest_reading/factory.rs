// ignore: idiomatic.arch/idiomatic-rust/variants-benched - manifest_reading adapters are five complementary Python package-manager formats (PEP 621, uv, Poetry, pip, Pipenv) composed together, not competing variants of one format
//! Builds the manifest reading adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `pep621` manifest reading adapter: `[project]` and the dependency groups of `pyproject.toml`.
#[must_use = "returns the PEP 621 manifest reading adapter"]
pub(crate) fn pep621<I, P, D>(
    policies: super::types::ManifestPolicies<I, P, D>,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
    D: crate::domain::dependencies::interface::RequirementSyntax + Send + Sync,
{
    super::adapters::pep621::adapter::ManifestReadingPep621Adapter { policies }
}

/// The `uv` manifest reading adapter: the workspace and the sources of `pyproject.toml`.
#[must_use = "returns the uv manifest reading adapter"]
pub(crate) fn uv<I, P>(
    packages: P,
    instruments: I,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
{
    super::adapters::uv::adapter::ManifestReadingUvAdapter {
        packages,
        instruments,
    }
}

/// The `poetry` manifest reading adapter: the tables of `pyproject.toml` Poetry reads.
#[must_use = "returns the Poetry manifest reading adapter"]
pub(crate) fn poetry<I, P, D>(
    policies: super::types::ManifestPolicies<I, P, D>,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
    D: crate::domain::dependencies::interface::RequirementSyntax + Send + Sync,
{
    super::adapters::poetry::adapter::ManifestReadingPoetryAdapter { policies }
}

/// The `pip` manifest reading adapter: the requirements files, over `available`.
#[must_use = "returns the pip manifest reading adapter"]
pub(crate) fn pip<I, P, D>(
    packages: P,
    dependencies: D,
    instruments: I,
    available: super::types::AvailableManifests,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
    D: crate::domain::dependencies::interface::RequirementSyntax + Send + Sync,
{
    super::adapters::pip::adapter::ManifestReadingPipAdapter::new(
        packages,
        dependencies,
        instruments,
        available.0,
    )
}

/// The `pipenv` manifest reading adapter: the `Pipfile`.
#[must_use = "returns the Pipenv manifest reading adapter"]
pub(crate) fn pipenv<I, P, D>(
    policies: super::types::ManifestPolicies<I, P, D>,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::Packages + Send + Sync,
    D: crate::domain::dependencies::interface::RequirementSyntax + Send + Sync,
{
    super::adapters::pipenv::adapter::ManifestReadingPipenvAdapter { policies }
}
