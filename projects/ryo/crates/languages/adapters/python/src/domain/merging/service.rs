//! Combines manifest declarations into packages grouped by directory.

use super::interface::Merging;
use crate::domain::packages::interface::Packages;

use crate::domain::packages::types::{Declared, Naming, Package};

/// The one package the manifests of a directory declare together, `group` being in the order of their paths; none for a group with no
/// manifest.
fn united(mut group: Vec<Package>) -> Option<Package> {
    let first = group
        .iter()
        .find(|package| package.declared.name != Naming::Unnamed)
        .or_else(|| group.first())?
        .manifest
        .clone();
    group.sort_by_key(|package| package.manifest != first);
    let mut declared = Declared {
        name: Naming::Unnamed,
        members: Vec::new(),
        excludes: Vec::new(),
        requirements: Vec::new(),
        sources: Vec::new(),
        overrides: Vec::new(),
    };
    for package in group {
        if declared.name == Naming::Unnamed {
            declared.name = package.declared.name;
        }
        extend_once(&mut declared.members, package.declared.members);
        extend_once(&mut declared.excludes, package.declared.excludes);
        extend_once(&mut declared.requirements, package.declared.requirements);
        extend_once(&mut declared.sources, package.declared.sources);
        extend_once(&mut declared.overrides, package.declared.overrides);
    }
    Some(Package {
        manifest: first,
        declared,
    })
}

/// `more` after `all`, each item not already there.
fn extend_once<Item>(all: &mut Vec<Item>, more: Vec<Item>)
where
    Item: PartialEq,
{
    for item in more {
        if !all.contains(&item) {
            all.push(item);
        }
    }
}

/// The `merging` concept's implementation.
#[derive(Debug)]
pub(crate) struct MergingService<P, I> {
    /// Manifest directory policy.
    packages: P,
    /// The provider's measuring kit.
    instruments: I,
}

impl<P: Packages, I: ryo_language::Instruments> MergingService<P, I> {
    /// Binds the kit once when linking the provider.
    #[must_use = "returns the package merger"]
    pub(crate) const fn new(packages: P, instruments: I) -> Self {
        Self {
            packages,
            instruments,
        }
    }
}

impl<P: Packages, I: ryo_language::Instruments> Merging for MergingService<P, I> {
    fn merged(&self, mut found: Vec<Package>) -> Vec<Package> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(MergingService.merged)
            )));
        found.sort_by(|left, right| left.manifest.cmp(&right.manifest));
        let mut groups: Vec<Vec<Package>> = Vec::new();
        for package in found {
            let directory = self.packages.directory_of(&package.manifest).0.to_owned();
            match groups.iter_mut().find(|group| {
                group
                    .first()
                    .is_some_and(|first| self.packages.directory_of(&first.manifest).0 == directory)
            }) {
                Some(group) => group.push(package),
                None => groups.push(vec![package]),
            }
        }
        let mut packages: Vec<Package> = groups.into_iter().filter_map(united).collect();
        packages.retain(|package| {
            package.declared.name != Naming::Unnamed
                || !package.declared.members.is_empty()
                || package
                    .declared
                    .requirements
                    .iter()
                    .any(|requirement| requirement.kind != ryo_language::DependencyKind::Build)
        });
        packages.sort_by(|left, right| left.manifest.cmp(&right.manifest));
        self.instruments.leave(mark, &[]);
        packages
    }
}
