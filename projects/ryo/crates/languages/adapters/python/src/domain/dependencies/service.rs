//! Read package requirements, redirects and workspace overrides.

use super::interface::Dependencies;
use crate::domain::packages::constants::{
    ALTERNATIVES, ARBITRARY_EQUAL, AUTHORITY, CLAUSES, DIRECT, EQUAL, GIT_SCHEME, MARKER, WILDCARD,
};
use crate::domain::packages::interface::Packages;
use crate::domain::packages::types::Specifier;
use crate::domain::patterns::constants::SEPARATOR;
use crate::domain::patterns::interface::MatchWorkspaces;
use crate::domain::patterns::types::PatternPart;
use crate::domain::unresolved_names::{interface::UnresolvedNames, types::Unresolved};

use crate::domain::packages::types::{
    Checkout, Declared, Dependency, Marker, Naming, Normalized, Package, PackageLocation,
    PackageMembership, PackageSet, PackageTarget, Parsed, Redirect, Reference, Replacement,
    Requirement, Revision, Wired, Wiring, Written,
};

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

/// Project dependencies bound to the provider's policies and recorder.
#[derive(Clone, Debug)]
pub(crate) struct DependenciesService<P, M, U, I> {
    /// Manifest paths and package identity.
    packages: P,
    /// Workspace matching policy.
    patterns: M,
    /// Dictionary symbols for unnamed requirements.
    unresolved: U,
    /// Provider recording kit.
    instruments: I,
}
impl<P: Packages, M: MatchWorkspaces, U: UnresolvedNames, I: ryo_language::Instruments>
    DependenciesService<P, M, U, I>
{
    /// Bind project policies once for all requested rows.
    #[must_use = "returns the bound project service"]
    pub(crate) const fn new(packages: P, patterns: M, unresolved: U, instruments: I) -> Self {
        Self {
            packages,
            patterns,
            unresolved,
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
                    && self.packages.directory_of(&other.manifest).0 == &*location.0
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
                            (_, ryo_language::DependencyOrigin::Workspace) => by_name(),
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
        members: &[PackageMembership],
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
impl<P: Packages, M: MatchWorkspaces, U: UnresolvedNames, I: ryo_language::Instruments> Dependencies
    for DependenciesService<P, M, U, I>
{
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

    fn pep440_exactness(&self, specifier: &Specifier) -> ryo_language::Flag {
        let pinned = specifier.0.split(CLAUSES).any(|clause| {
            let clause = clause.trim();
            clause.starts_with(ARBITRARY_EQUAL)
                || clause.strip_prefix(EQUAL).is_some_and(|version| {
                    !version.trim().is_empty() && !version.trim_end().ends_with(WILDCARD)
                })
        });
        if pinned {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        }
    }

    fn poetry_exactness(&self, specifier: &Specifier) -> ryo_language::Flag {
        if specifier.0.contains(ALTERNATIVES) {
            return ryo_language::Flag::Lowered;
        }
        let bare = specifier.0.split(CLAUSES).any(|clause| {
            let clause = clause.trim();
            clause
                .chars()
                .next()
                .is_some_and(|each| each.is_ascii_digit())
                && !clause.contains(WILDCARD)
        });
        if bare || self.pep440_exactness(specifier) == ryo_language::Flag::Raised {
            ryo_language::Flag::Raised
        } else {
            ryo_language::Flag::Lowered
        }
    }
}

impl<P: Packages, M: MatchWorkspaces, U: UnresolvedNames, I: ryo_language::Instruments>
    super::interface::ReadDependencies for DependenciesService<P, M, U, I>
{
    fn dependencies_of(&self, packages: &PackageSet) -> Vec<Dependency> {
        let mut found = Vec::new();
        let members = self.patterns.members_of(&packages.packages);
        for package in &packages.packages {
            for requirement in &package.declared.requirements {
                let read = self.packages.parsed(&requirement.written);
                let replacement = self.replacement_of(packages, &members, package, &read.name);
                for target in self.targets_of(packages, package, requirement, &read) {
                    let (binding, name) = match (
                        &requirement.reference,
                        target.package.map(|each| &each.declared.name),
                    ) {
                        (Reference::Located(_), Some(Naming::Unnamed)) => continue,
                        (Reference::Located(_), Some(Naming::Named(named)))
                            if read.name != self.packages.normalized(named) =>
                        {
                            (Some(named.clone()), Some(self.packages.normalized(named)))
                        }
                        // A requirement that writes no name, and no package of the repository names, has no name to give.
                        _ if read.written.0.is_empty() => (None, None),
                        _ => (Some(read.written.clone()), Some(read.name.clone())),
                    };
                    let dependency = Dependency {
                        source: package.manifest.clone(),
                        target: target.package.map(|each| each.manifest.clone()),
                        binding,
                        package: name,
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
        found
    }

    fn wirings_in(&self, files: &[ryo_language::FilePath], packages: &PackageSet) -> Wired<Wiring> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DependencyReader.wirings_in)
            )));
        let rows = self
            .dependencies_of(packages)
            .into_iter()
            .filter_map(|dependency| {
                Some(Wiring {
                    unnamed: self.unresolved.unknown(Unresolved::UnnamedRequirement),
                    source: self.packages.file_of(files, &dependency.source)?,
                    target: match &dependency.target {
                        Some(target) => self.packages.file_of(files, target)?,
                        None => ryo_language::NO_FILE,
                    },
                    dependency,
                })
            })
            .collect();
        let result = Wired {
            rows,
            refused: self.packages.causes_of(packages),
        };
        self.instruments.leave(mark, &[]);
        result
    }
}
