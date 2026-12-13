//! The `package_dependency` relation of the language: each dependency a package of the repository declares, with the manifest of the
//! package depended on when the repository holds it.

use crate::domain::dependencies::interface::Dependencies as _;
use crate::domain::dependencies::service::DependenciesService;
use crate::domain::link_state::interface::LinkState as _;
use crate::domain::link_state::service::LinkStateService;
use crate::domain::links::types::Linked;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use core::convert::identity;

use crate::domain::packages::types::{Analysis, Located};

/// The reader the `ryo_language::reads!` below binds the `package_dependency` relation's rows to.
pub(crate) struct PackageDependencyItem;

// A manifest Cargo refused declares nothing, so what it would have said is missing; a package depended on that no workspace holds was
// not read, so what it declares is missing too: that is said of its own manifest, whose rows they are.
ryo_language::reads! {
    PackageDependencyItem => ryo_language::PackageDependency, manifests(Linked) |input, symbols, kit|
    model located: Located = (input.derived.packages.as_ref().map(|packages| LinkStateService::new(kit).located_of(&input.derived.placement.listed, packages))) {
        each (&located.packages.refused) as refused {
            partial PackagesService.refusal_cause(refused).to_string() => ryo_language::Missing::Any;
        }
        each (&located.packages.dependencies) as dependency {
            when identity(PackagesService.is_unanalyzed(&located.packages, dependency)) {
                // The rows missing are the ones the package depended on would write, about its own manifest.
                Analysis::Unanalyzed => {
                    given target = dependency.target.as_ref()?;
                    given unread = located.listed.get(target).copied()?;
                    partial_at unread, PackagesService.unanalyzed_cause(&dependency.source,target).to_string() => ryo_language::Missing::Any;
                }
                Analysis::Analyzed => {}
            }
            given source = located.listed.get(&dependency.source).copied()?;
            given target = (match &dependency.target {
                Some(target) => located.listed.get(target).copied(),
                None => Some(ryo_language::NO_FILE),
            })?;
            row {
                source: value(source),
                target: value(target),
                binding: value(PackagesService.named(symbols, ryo_language::NameText::from(&*dependency.binding.0))),
                package: value(PackagesService.named(symbols, ryo_language::NameText::from(&*dependency.package.0))),
                kind: value(dependency.kind),
                condition: value(PackagesService.named(symbols, ryo_language::NameText::from(&*dependency.condition.0))),
                optional: value(dependency.optional),
                origin: value(dependency.origin),
                requirement: value(PackagesService.named(symbols, DependenciesService.requirement_text(&dependency.requirement))),
                exact: value(DependenciesService.exactness(&dependency.requirement)),
                branch: value(PackagesService.named(symbols, DependenciesService.revision_text(&dependency.checkout.branch))),
                tag: value(PackagesService.named(symbols, DependenciesService.revision_text(&dependency.checkout.tag))),
                revision: value(PackagesService.named(symbols, DependenciesService.revision_text(&dependency.checkout.rev))),
                // A Cargo dependency names no version of Rust: `rust-version` is the package's own.
                interpreter: value(ryo_language::NO_SYMBOL),
                catalog: value(PackagesService.named(symbols, DependenciesService.catalog_text(dependency.inheritance))),
                replacement: value(PackagesService.named(symbols, DependenciesService.replacement_text(&dependency.replacement))),
            }
        }
    }
}
