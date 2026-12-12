//! The `dependencies` concept's interface.

use crate::domain::packages::types::Specifier;
use crate::domain::packages::types::{
    Checkout, Dependency, PackageSet, Revision, Wired, Wiring, Written,
};
use crate::domain::patterns::types::PatternPart;

/// The `dependencies` concept interface.
pub(crate) trait Dependencies {
    /// Repository reader bound to the project worker.
    type Reader<'i, I: ryo_language::Instruments + 'i>: ReadDependencies;

    /// Borrow the worker's instruments for a manifest relation.
    fn reader<'i, I>(&self, instruments: &'i I) -> Self::Reader<'i, I>
    where
        I: ryo_language::Instruments;

    /// The requirements of the packages, each on the package of the repository found by the normalized name or by the directory the
    /// manifest names, or on none when the repository holds no such package.
    #[must_use = "returns a value that should be used by the caller"]
    fn dependencies_of(&self, packages: &PackageSet) -> Vec<Dependency>;

    /// The revision a git URL names after the `@` that ends its path (`git+https://host/repo.git@v1.0#egg=repo` names `v1.0`); empty for
    /// a URL of another scheme or one that names none. The `@` of a user before the host is not it.
    #[must_use = "returns a value that should be used by the caller"]
    fn url_revision(&self, url: PatternPart<'_>) -> Revision;

    /// The revision of a git repository a PEP 508 requirement names: the one its direct reference's URL names (`name @ url`).
    #[must_use = "returns a value that should be used by the caller"]
    fn checkout_of(&self, requirement: &Written) -> Checkout;

    /// Whether a PEP 440 version specifier admits one version only: one of its clauses is `===` or `==` with no wildcard. A conjunction
    /// with such a clause admits at most that version.
    #[must_use = "returns a value that should be used by the caller"]
    fn pep440_exactness(&self, specifier: &Specifier) -> ryo_language::Flag;

    /// Whether a Poetry constraint admits one version only: with no alternative, one of its clauses is a bare version (`1.2.3`, which
    /// Poetry reads as `==1.2.3`) or a PEP 440 pin. A caret, a tilde, a wildcard and a range admit more.
    #[must_use = "returns a value that should be used by the caller"]
    fn poetry_exactness(&self, specifier: &Specifier) -> ryo_language::Flag;
}

/// Read one requested manifest relation across the repository.
pub(crate) trait ReadDependencies {
    /// The requirements between the manifests of the run, as the rows of `package_dependency`.
    #[must_use = "returns a value that should be used by the caller"]
    fn wirings_in(&self, files: &[ryo_language::FilePath], packages: &PackageSet) -> Wired<Wiring>;
}
