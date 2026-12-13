//! The `package_dependency` relation of the language: each dependency a package of the repository declares, with the manifest of the
//! package depended on when the repository holds it.

use crate::domain::dependencies::interface::Dependencies as _;
use crate::domain::links::types::ProjectRows;
use crate::domain::manifests::interface::RowReaders;
use crate::domain::packages::interface::Packages as _;
use core::convert::identity;

use crate::domain::packages::types::{Analysis, Located};

/// The reader the `ryo_language::reads!` below binds the `package_dependency` relation's rows to.
pub(crate) struct PackageDependencyItem<R>(pub(crate) core::marker::PhantomData<R>);

// A manifest Cargo refused declares nothing, so what it would have said is missing; a package depended on that no workspace holds was
// not read, so what it declares is missing too: that is said of its own manifest, whose rows they are.
ryo_language::reads! {
    PackageDependencyItem<R: RowReaders> => ryo_language::PackageDependency, manifests(ProjectRows<R>) |input, symbols|
    model located: Located = (input.derived.facts.located.as_ref()) {
        given packages = input.derived.readers.packages();
        given dependencies = input.derived.readers.dependencies();
        each (&located.packages.refused) as refused {
            partial packages.refusal_cause(refused).to_string() => ryo_language::Missing::Any;
        }
        each (&located.packages.dependencies) as dependency {
            given listed = located.listed.as_ref()?;
            when identity(packages.is_unanalyzed(&located.packages, dependency)) {
                // The rows missing are the ones the package depended on would write, about its own manifest.
                Analysis::Unanalyzed => {
                    given target = dependency.target.as_ref()?;
                    given unread = listed.get(target).copied()?;
                    partial_at unread, packages.unanalyzed_cause(&dependency.source,target).to_string() => ryo_language::Missing::Any;
                }
                Analysis::Analyzed => {}
            }
            given source = listed.get(&dependency.source).copied()?;
            given target = (match &dependency.target {
                Some(target) => listed.get(target).copied(),
                None => Some(ryo_language::NO_FILE),
            })?;
            row {
                source: value(source),
                target: value(target),
                binding: value(packages.named(symbols, ryo_language::NameText::from(&*dependency.binding.0))),
                package: value(packages.named(symbols, ryo_language::NameText::from(&*dependency.package.0))),
                kind: value(dependency.kind),
                condition: value(packages.named(symbols, ryo_language::NameText::from(&*dependency.condition.0))),
                optional: value(dependency.optional),
                origin: value(dependency.origin),
                requirement: value(packages.named(symbols, dependencies.requirement_text(&dependency.requirement))),
                exact: value(dependencies.exactness(&dependency.requirement)),
                branch: value(packages.named(symbols, dependencies.revision_text(&dependency.checkout.branch))),
                tag: value(packages.named(symbols, dependencies.revision_text(&dependency.checkout.tag))),
                revision: value(packages.named(symbols, dependencies.revision_text(&dependency.checkout.rev))),
                // A Cargo dependency names no version of Rust: `rust-version` is the package's own.
                interpreter: value(ryo_language::NO_SYMBOL),
                catalog: value(packages.named(symbols, dependencies.catalog_text(dependency.inheritance))),
                replacement: value(packages.named(symbols, dependencies.replacement_text(&dependency.replacement))),
            }
        }
    }
}
