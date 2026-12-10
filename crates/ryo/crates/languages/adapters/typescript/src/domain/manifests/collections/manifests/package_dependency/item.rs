//! Every requirement a package of the repository declares, on another of its packages or outside it, and its configuration references.

use crate::domain::catalogs::interface::Catalogs as _;
use crate::domain::catalogs::service::CatalogsService;
use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{Dependency, PackageProjection};
use ryo_language::{ByteSlice, NameText, SymbolTable as _, SymbolTableService};

/// Answers the `package-dependency` rows of the repository's TypeScript manifests and files.
pub(crate) struct PackageDependencyItem;

ryo_language::reads! {
    PackageDependencyItem => ryo_language::PackageDependency, manifests(Linked) |input, symbols|
    model projection: PackageProjection<Dependency> = (Some(PackagesService.dependencies(&input.request.files, LinksService.packages_in(input)))) {
        each (&projection.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&projection.rows) as dependency {
            row {
                source: value(dependency.source),
                target: value(dependency.target),
                binding: value(PackagesService.named(symbols, &dependency.requirement.binding)),
                package: value(PackagesService.named(symbols, &dependency.requirement.package)),
                kind: value(dependency.requirement.kind),
                condition: value(ryo_language::NO_SYMBOL),
                optional: value(dependency.requirement.optional),
                origin: value(dependency.requirement.origin),
                requirement: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(dependency.requirement.spec.0.as_ref()))),
                exact: value(CatalogsService.exactness(&dependency.requirement.spec)),
                // A package.json git spec names a commit-ish, not said to be a branch or a tag: it is the `revision`.
                branch: value(ryo_language::NO_SYMBOL),
                tag: value(ryo_language::NO_SYMBOL),
                revision: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(CatalogsService.revision_of(&dependency.requirement.spec, dependency.requirement.origin).0))),
                // A package.json dependency names no version of Node: `engines` is the package's own.
                interpreter: value(ryo_language::NO_SYMBOL),
                catalog: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(dependency.requirement.written_catalog.0.as_ref()))),
                replacement: value(SymbolTableService.intern_derived(symbols, ByteSlice::from(&[][..]), NameText::from(dependency.replacement.0.as_ref()))),
            }
        }
    }
}
