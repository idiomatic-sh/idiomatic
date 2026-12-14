//! The `package_dependency` relation of the language: each requirement of a package, on another package of the repository found by
//! the normalized name or the directory, or on a package outside it, whose row has no target. A requirement that writes no name (a
//! URL or a path alone) has the unknown value of an unnamed requirement for its binding and its package.

use crate::domain::links::types::Linked;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;

use crate::domain::unresolved_names::types::Unresolved;

use crate::domain::packages::types::{Wired, Wiring};

/// Manifest values have no source span and are interned as derived text.
fn named(
    symbols: &mut ryo_language::Symbols,
    text: ryo_language::NameText<'_>,
) -> ryo_language::Symbol {
    ryo_language::SymbolTable::intern_derived(
        &ryo_language::SymbolTableService,
        symbols,
        ryo_language::ByteSlice::from(&[][..]),
        text,
    )
}

/// Answers the `package-dependency` rows of the repository's Python manifests and files.
pub(crate) struct PackageDependencyItem;

// A manifest the tool refused declares nothing, so what it would have said is missing.
ryo_language::reads! {
    PackageDependencyItem => ryo_language::PackageDependency, manifests(Linked) |input, symbols|
    model wired: Wired<Wiring> = (Some(&input.derived.wirings)) {
        each (&wired.refused) as refused {
            partial refused.0 => ryo_language::Missing::Any;
        }
        each (&wired.rows) as wiring {
            row {
                source: value(wiring.source),
                target: value(wiring.target),
                binding: value(wiring.dependency.binding.as_ref().map_or(UnresolvedNamesService.unknown(Unresolved::UnnamedRequirement), |binding| named(symbols, ryo_language::NameText::from(binding.0.as_ref())))),
                package: value(wiring.dependency.package.as_ref().map_or(UnresolvedNamesService.unknown(Unresolved::UnnamedRequirement), |package| named(symbols, ryo_language::NameText::from(package.0.as_ref())))),
                kind: value(wiring.dependency.kind),
                condition: value(named(symbols, ryo_language::NameText::from(wiring.dependency.condition.0.as_ref()))),
                optional: value(wiring.dependency.optional),
                origin: value(wiring.dependency.origin),
                requirement: value(named(symbols, ryo_language::NameText::from(wiring.dependency.requirement.0.as_ref()))),
                exact: value(wiring.dependency.exact),
                branch: value(named(symbols, ryo_language::NameText::from(wiring.dependency.checkout.branch.0.as_ref()))),
                tag: value(named(symbols, ryo_language::NameText::from(wiring.dependency.checkout.tag.0.as_ref()))),
                revision: value(named(symbols, ryo_language::NameText::from(wiring.dependency.checkout.revision.0.as_ref()))),
                interpreter: value(named(symbols, ryo_language::NameText::from(wiring.dependency.interpreter.0.as_ref()))),
                // No Python manifest takes a requirement from a shared table: uv's `workspace = true` is where the package comes from.
                catalog: value(ryo_language::NO_SYMBOL),
                replacement: value(named(symbols, ryo_language::NameText::from(wiring.dependency.replacement.0.as_ref()))),
            }
        }
    }
}
