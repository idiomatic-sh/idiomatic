//! Every requirement a package of the repository declares, on another of its packages or outside it, and its configuration references.

use crate::domain::links::types::Linked;
use crate::domain::packages::types::PackageView;
use crate::domain::packages::types::Spec;
use crate::domain::packages::types::{Dependency, PackageProjection};
use ryo_language::Flag;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::PackageDependency;
use ryo_language::Symbol;

/// Answers the `package-dependency` rows of the repository's TypeScript manifests and files.
pub(crate) struct PackageDependencyItem;

ryo_language::reads! {
    PackageDependencyItem => PackageDependency, manifests(Linked) |input, symbols, _kit, worker|
    model projection: PackageProjection<Dependency> = (Some(PackageProjection::from(PackageView::from(input)))) {
        each (&projection.refused) as refused {
            partial refused.reason.as_ref() => Missing::Any;
        }
        each (&projection.rows) as dependency {
            row {
                source: value(dependency.source),
                target: value(dependency.target),
                binding: value(worker.intern(symbols, NameText::from(dependency.requirement.binding.0.as_ref()))),
                package: value(worker.intern(symbols, NameText::from(dependency.requirement.package.0.as_ref()))),
                kind: value(dependency.requirement.kind),
                condition: value(Symbol::NO_SYMBOL),
                optional: value(dependency.requirement.optional),
                origin: value(dependency.requirement.origin),
                requirement: value(worker.intern(symbols, NameText::from(dependency.requirement.spec.0.as_ref()))),
                exact: value(Flag::from(&dependency.requirement.spec)),
                // A package.json git spec names a commit-ish, not said to be a branch or a tag: it is the `revision`.
                branch: value(Symbol::NO_SYMBOL),
                tag: value(Symbol::NO_SYMBOL),
                revision: value(worker.intern(symbols, NameText::from(Spec::from(&dependency.requirement).0))),
                // A package.json dependency names no version of Node: `engines` is the package's own.
                interpreter: value(Symbol::NO_SYMBOL),
                catalog: value(worker.intern(symbols, NameText::from(dependency.requirement.written_catalog.0.as_ref()))),
                replacement: value(worker.intern(symbols, NameText::from(dependency.replacement.0.as_ref()))),
            }
        }
    }
}
