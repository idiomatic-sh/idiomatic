//! The `package_dependency` relation of the language: each requirement of a module, on another module of the repository found by its
//! path or by the directory a `replace` sends it to, or on a module outside it, whose row has no target.

use crate::domain::links::types::Linked;
use crate::domain::modules::constants::NO_CONDITION;
use crate::domain::modules::types::{Replacing, Wired, Wiring};
use ryo_language::DependencyKind;
use ryo_language::Flag;
use ryo_language::Missing;
use ryo_language::NameText;
use ryo_language::Optionality;
use ryo_language::PackageDependency;
use ryo_language::Symbol;
/// The reader the `project` contract hands the `package_dependency` relation to, which reads its rows from the repository's manifests.
pub(crate) struct PackageDependencyItem;

// A manifest the tool refused declares nothing, so what it would have said is missing.
ryo_language::reads! {
    PackageDependencyItem => PackageDependency, manifests(Linked) |input, symbols, _kit, worker|
    model wired: Wired<Wiring> = (Some(Wired::from((input.request.files,&input.derived.modules)))) {
        each (&wired.refused) as refused {
            partial refused.0 => Missing::Any;
        }
        each (&wired.rows) as wiring {
            row {
                source: value(wiring.source),
                target: value(wiring.target),
                binding: value(worker.intern(symbols, NameText::from(wiring.path.0.as_ref()))),
                package: value(worker.intern(symbols, NameText::from(wiring.path.0.as_ref()))),
                kind: value(DependencyKind::Normal),
                condition: value(worker.intern(symbols, NameText::from(NO_CONDITION))),
                optional: value(Optionality::Required),
                origin: value(wiring.origin),
                requirement: value(worker.intern(symbols, NameText::from(wiring.version.0.as_ref()))),
                exact: value(Flag::Lowered),
                branch: value(Symbol::NO_SYMBOL),
                tag: value(Symbol::NO_SYMBOL),
                revision: value(Symbol::NO_SYMBOL),
                interpreter: value(Symbol::NO_SYMBOL),
                catalog: value(Symbol::NO_SYMBOL),
                replacement: value(worker.intern(
                    symbols,
                    NameText::from(Replacing::from(wiring.replacement.as_ref()).0.as_str()),
                )),
            }
        }
    }
}
