//! The `package_dependency` relation of the language: each requirement of a package, on another package of the repository found by
//! the normalized name or the directory, or on a package outside it, whose row has no target. A requirement that writes no name (a
//! URL or a path alone) has the unknown value of an unnamed requirement for its binding and its package.

use crate::domain::dependencies::interface::{Dependencies as _, ReadDependencies as _};
use crate::domain::dependencies::service::DependenciesService;
use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::packages::types::{Wired, Wiring};

/// Answers the `package-dependency` rows of the repository's Python manifests and files.
pub(crate) struct PackageDependencyItem;

// A manifest the tool refused declares nothing, so what it would have said is missing.
ryo_language::reads! {
    PackageDependencyItem => ryo_language::PackageDependency, manifests(Linked) |input, symbols, kit|
    model wired: Wired<Wiring> = (Some(DependenciesService.reader(kit).wirings_in(input.request.files, LinksService.packages_in(input)))) {
        each (&wired.refused) as refused {
            partial refused.0 => ryo_language::Missing::Any;
        }
        each (&wired.rows) as wiring {
            row {
                source: value(wiring.source),
                target: value(wiring.target),
                binding: value(wiring.dependency.binding.as_ref().map_or(UnresolvedNamesService.unknown(Unresolved::UnnamedRequirement), |binding| PackagesService.named(symbols, ryo_language::NameText::from(binding.0.as_ref())))),
                package: value(wiring.dependency.package.as_ref().map_or(UnresolvedNamesService.unknown(Unresolved::UnnamedRequirement), |package| PackagesService.named(symbols, ryo_language::NameText::from(package.0.as_ref())))),
                kind: value(wiring.dependency.kind),
                condition: value(PackagesService.named(symbols, ryo_language::NameText::from(wiring.dependency.condition.0.as_ref()))),
                optional: value(wiring.dependency.optional),
                origin: value(wiring.dependency.origin),
                requirement: value(PackagesService.named(symbols, ryo_language::NameText::from(wiring.dependency.requirement.0.as_ref()))),
                exact: value(wiring.dependency.exact),
                branch: value(PackagesService.named(symbols, ryo_language::NameText::from(wiring.dependency.checkout.branch.0.as_ref()))),
                tag: value(PackagesService.named(symbols, ryo_language::NameText::from(wiring.dependency.checkout.tag.0.as_ref()))),
                revision: value(PackagesService.named(symbols, ryo_language::NameText::from(wiring.dependency.checkout.revision.0.as_ref()))),
                interpreter: value(PackagesService.named(symbols, ryo_language::NameText::from(wiring.dependency.interpreter.0.as_ref()))),
                // No Python manifest takes a requirement from a shared table: uv's `workspace = true` is where the package comes from.
                catalog: value(ryo_language::NO_SYMBOL),
                replacement: value(PackagesService.named(symbols, ryo_language::NameText::from(wiring.dependency.replacement.0.as_ref()))),
            }
        }
    }
}
