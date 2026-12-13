//! The `package_dependency` relation of the language: each requirement of a module, on another module of the repository found by its
//! path or by the directory a `replace` sends it to, or on a module outside it, whose row has no target.

use crate::domain::manifests::types::ProjectData;
use crate::domain::modules::constants::NO_CONDITION;
use crate::domain::modules::interface::ModuleProjection as _;
use crate::domain::modules::types::{Wired, Wiring};
use ryo_language::{
    DependencyKind, Flag, Missing, NO_SYMBOL, NameText, Optionality, PackageDependency,
};

/// The reader the `project` contract hands the `package_dependency` relation to, which reads its rows from the repository's manifests.
pub(crate) struct PackageDependencyItem;

// A manifest the tool refused declares nothing, so what it would have said is missing.
ryo_language::reads! {
    PackageDependencyItem => PackageDependency, manifests(ProjectData) |input, symbols|
    model wired: Wired<Wiring> = (Some(input.derived.linked.modules.wirings_in(input.request.files))) {
        each (&wired.refused) as refused {
            partial refused.0 => Missing::Any;
        }
        each (&wired.rows) as wiring {
            row {
                source: value(wiring.source),
                target: value(wiring.target),
                binding: value((input.derived.named)(symbols, NameText::from(wiring.path.0.as_ref()))),
                package: value((input.derived.named)(symbols, NameText::from(wiring.path.0.as_ref()))),
                kind: value(DependencyKind::Normal),
                condition: value((input.derived.named)(symbols, NameText::from(NO_CONDITION))),
                optional: value(Optionality::Required),
                origin: value(wiring.origin),
                requirement: value((input.derived.named)(symbols, NameText::from(wiring.version.0.as_ref()))),
                exact: value(Flag::Lowered),
                branch: value(NO_SYMBOL),
                tag: value(NO_SYMBOL),
                revision: value(NO_SYMBOL),
                interpreter: value(NO_SYMBOL),
                catalog: value(NO_SYMBOL),
                replacement: value((input.derived.named)(symbols,
                    NameText::from(input.derived.linked.modules.replacement_text(wiring.replacement.as_ref()).0.as_str()),
                )),
            }
        }
    }
}
