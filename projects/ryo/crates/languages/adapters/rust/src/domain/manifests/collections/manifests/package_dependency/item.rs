//! The `package_dependency` relation of the language: each dependency a package of the repository declares, with the manifest of the
//! package depended on when the repository holds it.

use crate::domain::links::types::Linked;
use crate::domain::packages::types::Cause;
use core::convert::identity;

use crate::domain::packages::types::{Analysis, Located};

/// The reader the `ryo_language::reads!` below binds the `package_dependency` relation's rows to.
pub(crate) struct PackageDependencyItem;

// A manifest Cargo refused declares nothing, so what it would have said is missing; a package depended on that no workspace holds was
// not read, so what it declares is missing too: that is said of its own manifest, whose rows they are.
ryo_language::reads! {
    PackageDependencyItem => ryo_language::PackageDependency, manifests(Linked) |input, symbols, _kit, worker|
    model located: Located = (input.derived.located.as_ref()) {
        each (&located.packages.refused) as refused {
            when identity(Analysis::from(refused)) {
                Analysis::Unanalyzed => {
                    partial Cause::from(refused).to_string() => ryo_language::Missing::Any;
                }
                Analysis::Analyzed => {}
            }
        }
        each (&located.packages.dependencies) as dependency {
            given listed = located.listed.as_ref()?;
            when identity(Analysis::from((&located.packages, dependency))) {
                // The rows missing are the ones the package depended on would write, about its own manifest.
                Analysis::Unanalyzed => {
                    given target = dependency.target.as_ref()?;
                    given unread = listed.get(target).copied()?;
                    partial_at unread, Cause::from((&dependency.source,target)).to_string() => ryo_language::Missing::Any;
                }
                Analysis::Analyzed => {}
            }
            given source = listed.get(&dependency.source).copied()?;
            given target = (match &dependency.target {
                Some(target) => listed.get(target).copied(),
                None => Some(ryo_language::FileId::NO_FILE),
            })?;
            row {
                source: value(source),
                target: value(target),
                binding: value(worker.intern(symbols, ryo_language::NameText::from(&*dependency.binding.0))),
                package: value(worker.intern(symbols, ryo_language::NameText::from(&*dependency.package.0))),
                kind: value(dependency.kind),
                condition: value(worker.intern(symbols, ryo_language::NameText::from(&*dependency.condition.0))),
                optional: value(dependency.optional),
                origin: value(dependency.origin),
                requirement: value(worker.intern(symbols, ryo_language::NameText::from(&dependency.requirement))),
                exact: value(ryo_language::Flag::from(&dependency.requirement)),
                branch: value(worker.intern(symbols, ryo_language::NameText::from(&dependency.checkout.branch))),
                tag: value(worker.intern(symbols, ryo_language::NameText::from(&dependency.checkout.tag))),
                revision: value(worker.intern(symbols, ryo_language::NameText::from(&dependency.checkout.rev))),
                // A Cargo dependency names no version of Rust: `rust-version` is the package's own.
                interpreter: value(ryo_language::Symbol::NO_SYMBOL),
                catalog: value(worker.intern(symbols, ryo_language::NameText::from(dependency.inheritance))),
                replacement: value(worker.intern(symbols, ryo_language::NameText::from(&dependency.replacement))),
            }
        }
    }
}
