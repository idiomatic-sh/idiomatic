//! Resolve Python dependencies from the supplied manifest data.
use super::interface::DependenciesServicePort;
use crate::domain::packages::constants::{
    ALTERNATIVES, ARBITRARY_EQUAL, AUTHORITY, CLAUSES, DIRECT, EQUAL, GIT_SCHEME, MARKER, WILDCARD,
};
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::packages::types::{
    Checkout, Declared, Dependency, DependencyName, ManifestPath, Marker, Naming, Normalized,
    Package, PackageDependencies, PackageLocation, PackageSet, PackageTarget, Parsed, Redirect,
    Reference, Replacement, Requirement, Revision, Specifier, Wired, Wiring, Written,
};
use crate::domain::patterns::constants::SEPARATOR;
use crate::domain::patterns::types::{Directory, PackageMembership, PatternPart};
use ryo_language::DependencyOrigin;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Symbol;
use ryo_language::author::types::FilePath;

/// The condition of a requirement whose source carries one too: both must hold.
fn conditioned(requirement: &Marker, source: Option<&Marker>) -> Marker {
    match source {
        Some(source) if !source.0.is_empty() && requirement.0.is_empty() => source.clone(),
        Some(source) if !source.0.is_empty() => {
            Marker(format!("({}) and ({})", requirement.0, source.0).into())
        }
        Some(_) | None => requirement.clone(),
    }
}

/// The revision a requirement names, or else the one its source names: a requirement's own wins.
fn checkout_with(requirement: &Checkout, source: Option<&Checkout>) -> Checkout {
    match source {
        Some(source) if *requirement == Checkout::default() => source.clone(),
        Some(_) | None => requirement.clone(),
    }
}

/// The `dependencies` concept's implementation.
#[derive(Clone, Debug)]
pub(super) struct DependenciesService<P, I> {
    /// Selected packages implementation.
    packages: P,
    /// Unknown term selected for requirements with no distribution name.
    unnamed: Symbol,
    /// Kit selected by the provider.
    instruments: I,
}

impl<P: PackagesServicePort, I: Instruments> DependenciesService<P, I> {
    /// Bind the inputs selected at project construction.
    pub(super) const fn new(packages: P, unnamed: Symbol, instruments: I) -> Self {
        Self {
            packages,
            unnamed,
            instruments,
        }
    }

    /// The name a package is known by, normalized; none for a manifest that declares no package.
    fn name_of(&self, declared: &Declared) -> Option<Normalized> {
        match &declared.name {
            Naming::Named(name) => Some(self.packages.normalized(name)),
            Naming::Unnamed => None,
        }
    }

    /// Where a requirement sends its package, other than the package that makes it: the package in the directory it names, or else the one
    /// of its name, which the manifest may send elsewhere for each condition; no package where the repository holds none. A name sent
    /// outside the repository has none, even when a package of the repository has that name; one sent to the workspace is found by name.
    fn targets_of<'a>(
        &self,
        packages: &'a PackageSet,
        package: &'a Package,
        requirement: &Requirement,
        read: &Parsed,
    ) -> Vec<PackageTarget<'a>> {
        let in_directory = |location: &PackageLocation| {
            packages.packages.iter().find(|other| {
                other.manifest != package.manifest
                    && Directory::from(&other.manifest).0 == &*location.0
            })
        };
        let by_name = || {
            packages.packages.iter().find(|other| {
                other.manifest != package.manifest
                    && self
                        .name_of(&other.declared)
                        .is_some_and(|name| name == read.name)
            })
        };
        let own = |found: Option<&'a Package>| PackageTarget {
            package: found,
            condition: None,
            origin: requirement.origin,
            checkout: None,
        };
        match &requirement.reference {
            Reference::Unresolvable => vec![own(None)],
            Reference::Located(location) => vec![own(in_directory(location))],
            Reference::Named => {
                let sent: Vec<&Redirect> = package
                    .declared
                    .sources
                    .iter()
                    .filter(|redirect| self.packages.normalized(&redirect.name) == read.name)
                    .collect();
                if sent.is_empty() {
                    return vec![own(by_name())];
                }
                sent.into_iter()
                    .map(|redirect| PackageTarget {
                        package: match (&redirect.location, redirect.origin) {
                            (_, DependencyOrigin::Workspace) => by_name(),
                            (Some(location), _) => in_directory(location),
                            (None, _) => None,
                        },
                        condition: Some(&redirect.marker),
                        origin: redirect.origin,
                        checkout: Some(&redirect.checkout),
                    })
                    .collect()
            }
        }
    }

    /// What the manifests put in the place of a requirement of `package` on `name`: the first of the requirements of the same name that the
    /// root of its install lists in uv's `override-dependencies` — a workspace that holds it, or its own manifest when no workspace holds
    /// it; empty when none does. uv reads the overrides of the workspace root alone: a member's own are not applied.
    fn replacement_of(
        &self,
        packages: &PackageSet,
        members: &[PackageMembership<ManifestPath>],
        package: &Package,
        name: &Normalized,
    ) -> Replacement {
        let member = members.iter().any(|membership| {
            membership.package == package.manifest && membership.workspace != package.manifest
        });
        packages
            .packages
            .iter()
            .filter(|each| {
                (each.manifest == package.manifest && !member)
                    || members.iter().any(|membership| {
                        membership.workspace == each.manifest
                            && membership.package == package.manifest
                    })
            })
            .flat_map(|each| &each.declared.overrides)
            .find(|each| &self.packages.parsed(each).name == name)
            .map_or_else(Replacement::default, |each| Replacement(each.0.clone()))
    }
}

impl<P: PackagesServicePort, I: Instruments> DependenciesServicePort for DependenciesService<P, I> {
    fn url_revision(&self, url: PatternPart<'_>) -> Revision {
        let url = url.0.trim();
        let Some(rest) = url.strip_prefix(GIT_SCHEME) else {
            return Revision::default();
        };
        let rest = rest.split('#').next().unwrap_or(rest);
        let path = rest
            .split_once(AUTHORITY)
            .map_or(rest, |(_, after)| after)
            .split_once(SEPARATOR)
            .map_or(<&str>::default(), |(_, path)| path);
        path.rsplit_once(DIRECT)
            .map_or_else(Revision::default, |(_, revision)| {
                Revision(revision.trim().into())
            })
    }

    fn checkout_of(&self, requirement: &Written) -> Checkout {
        Checkout {
            revision: requirement
                .0
                .split(MARKER)
                .next()
                .and_then(|head| head.split_once(DIRECT))
                .map_or_else(Revision::default, |(_, url)| {
                    self.url_revision(PatternPart(url))
                }),
            ..Checkout::default()
        }
    }

    fn pep440_exactness(&self, specifier: &Specifier) -> Flag {
        let pinned = specifier.0.split(CLAUSES).any(|clause| {
            let clause = clause.trim();
            clause.starts_with(ARBITRARY_EQUAL)
                || clause.strip_prefix(EQUAL).is_some_and(|version| {
                    !version.trim().is_empty() && !version.trim_end().ends_with(WILDCARD)
                })
        });
        if pinned { Flag::Raised } else { Flag::Lowered }
    }

    fn poetry_exactness(&self, specifier: &Specifier) -> Flag {
        if specifier.0.contains(ALTERNATIVES) {
            return Flag::Lowered;
        }
        let bare = specifier.0.split(CLAUSES).any(|clause| {
            let clause = clause.trim();
            clause
                .chars()
                .next()
                .is_some_and(|each| each.is_ascii_digit())
                && !clause.contains(WILDCARD)
        });
        if bare || self.pep440_exactness(specifier) == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn dependencies_of(&self, packages: &PackageSet) -> PackageDependencies {
        let mut found = Vec::new();
        let members = self.packages.members_of(packages);
        for package in &packages.packages {
            for requirement in &package.declared.requirements {
                let read = self.packages.parsed(&requirement.written);
                let replacement = self.replacement_of(packages, &members, package, &read.name);
                for target in self.targets_of(packages, package, requirement, &read) {
                    let name = match (
                        &requirement.reference,
                        target.package.map(|each| &each.declared.name),
                    ) {
                        (Reference::Located(_), Some(Naming::Unnamed)) => continue,
                        (Reference::Located(_), Some(Naming::Named(named)))
                            if read.name != self.packages.normalized(named) =>
                        {
                            DependencyName::Named {
                                binding: named.clone(),
                                package: self.packages.normalized(named),
                            }
                        }
                        // A requirement that writes no name, and no package of the repository names, has no name to give.
                        _ if read.written.0.is_empty() => DependencyName::Unnamed(self.unnamed),
                        _ => DependencyName::Named {
                            binding: read.written.clone(),
                            package: read.name.clone(),
                        },
                    };
                    let dependency = Dependency {
                        source: package.manifest.clone(),
                        target: target.package.map(|each| each.manifest.clone()),
                        name,
                        origin: target.origin,
                        kind: requirement.kind,
                        condition: conditioned(&read.marker, target.condition),
                        optional: requirement.optional,
                        requirement: requirement.specifier.clone(),
                        exact: requirement.exact,
                        checkout: checkout_with(&requirement.checkout, target.checkout),
                        interpreter: requirement.interpreter.clone(),
                        replacement: replacement.clone(),
                    };
                    if !found.contains(&dependency) {
                        found.push(dependency);
                    }
                }
            }
        }
        PackageDependencies(found)
    }

    fn wirings_in(&self, files: &[FilePath], packages: &PackageSet) -> Wired<Wiring> {
        // Preserve the original reader point used by manifest replays.
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DependencyReader.wirings_in)
        )));
        let rows = self
            .dependencies_of(packages)
            .into_iter()
            .filter_map(|dependency| {
                Some(Wiring {
                    source: Option::from(self.packages.file_of(files, &dependency.source))?,
                    target: match &dependency.target {
                        Some(target) => Option::from(self.packages.file_of(files, target))?,
                        None => FileId::NO_FILE,
                    },
                    dependency,
                })
            })
            .collect();
        let result = Wired {
            rows,
            refused: self.packages.causes_of(packages).0,
        };
        self.instruments.leave(mark, &[]);
        result
    }
}
