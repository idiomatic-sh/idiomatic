//! Every requirement a package of the repository declares, on another of its packages or outside it, and its configuration references.

use crate::domain::catalogs::interface::Catalogs as _;
use crate::domain::manifests::interface::{ProjectRows, RowReaders};
use crate::domain::packages::interface::{ManifestSymbols as _, Packages as _};
use crate::domain::packages::types::{Dependency, PackageProjection};
use ryo_language::NameText;

/// Answers the `package-dependency` rows of the repository's TypeScript manifests and files.
pub(crate) struct PackageDependencyItem<R>(pub(crate) core::marker::PhantomData<fn() -> R>);

ryo_language::reads! {
    PackageDependencyItem<R: RowReaders> => ryo_language::PackageDependency, manifests(ProjectRows<R>) |input, symbols|
    model projection: PackageProjection<Dependency> = (Some(input.derived.readers.packages().dependencies(input.request.files, &input.derived.linked.packages))) {
        each (&projection.refused) as refused {
            partial refused.reason.as_ref() => ryo_language::Missing::Any;
        }
        each (&projection.rows) as dependency {
            row {
                source: value(dependency.source),
                target: value(dependency.target),
                binding: value(input.derived.readers.packages().named(symbols, &dependency.requirement.binding)),
                package: value(input.derived.readers.packages().named(symbols, &dependency.requirement.package)),
                kind: value(dependency.requirement.kind),
                condition: value(ryo_language::NO_SYMBOL),
                optional: value(dependency.requirement.optional),
                origin: value(dependency.requirement.origin),
                requirement: value(input.derived.readers.symbols().intern(symbols, NameText::from(dependency.requirement.spec.0.as_ref()))),
                exact: value(input.derived.readers.catalogs().exactness(&dependency.requirement.spec)),
                // A package.json git spec names a commit-ish, not said to be a branch or a tag: it is the `revision`.
                branch: value(ryo_language::NO_SYMBOL),
                tag: value(ryo_language::NO_SYMBOL),
                revision: value(input.derived.readers.symbols().intern(symbols, NameText::from(input.derived.readers.catalogs().revision_of(&dependency.requirement.spec, dependency.requirement.origin).0))),
                // A package.json dependency names no version of Node: `engines` is the package's own.
                interpreter: value(ryo_language::NO_SYMBOL),
                catalog: value(input.derived.readers.symbols().intern(symbols, NameText::from(dependency.requirement.written_catalog.0.as_ref()))),
                replacement: value(input.derived.readers.symbols().intern(symbols, NameText::from(dependency.replacement.0.as_ref()))),
            }
        }
    }
}
