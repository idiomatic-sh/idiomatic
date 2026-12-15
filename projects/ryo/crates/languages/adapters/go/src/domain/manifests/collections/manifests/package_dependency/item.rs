//! The `package_dependency` relation of the language: each requirement of a module, on another module of the repository found by its
//! path or by the directory a `replace` sends it to, or on a module outside it, whose row has no target.

use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::modules::constants::NO_CONDITION;
use crate::domain::modules::interface::Modules as _;
use crate::domain::modules::service::ModulesService;
use crate::domain::modules::types::{Wired, Wiring};
use ryo_language::{
    DependencyKind, Flag, Missing, NameText, Optionality, PackageDependency, Symbol,
};

/// The reader the `project` contract hands the `package_dependency` relation to, which reads its rows from the repository's manifests.
pub(crate) struct PackageDependencyItem;

// A manifest the tool refused declares nothing, so what it would have said is missing.
ryo_language::reads! {
    PackageDependencyItem => PackageDependency, manifests(Linked) |input, symbols|
    model wired: Wired<Wiring> = (Some(ModulesService.wirings_in(input.request.files, LinksService.modules_in(input)))) {
        each (&wired.refused) as refused {
            partial refused.0 => Missing::Any;
        }
        each (&wired.rows) as wiring {
            row {
                source: value(wiring.source),
                target: value(wiring.target),
                binding: value(LinksService.named_symbol(symbols, NameText::from(wiring.path.0.as_ref()))),
                package: value(LinksService.named_symbol(symbols, NameText::from(wiring.path.0.as_ref()))),
                kind: value(DependencyKind::Normal),
                condition: value(LinksService.named_symbol(symbols, NameText::from(NO_CONDITION))),
                optional: value(Optionality::Required),
                origin: value(wiring.origin),
                requirement: value(LinksService.named_symbol(symbols, NameText::from(wiring.version.0.as_ref()))),
                exact: value(Flag::Lowered),
                branch: value(Symbol::NO_SYMBOL),
                tag: value(Symbol::NO_SYMBOL),
                revision: value(Symbol::NO_SYMBOL),
                interpreter: value(Symbol::NO_SYMBOL),
                catalog: value(Symbol::NO_SYMBOL),
                replacement: value(LinksService.named_symbol(
                    symbols,
                    NameText::from(ModulesService.replacement_text(wiring.replacement.as_ref()).0.as_str()),
                )),
            }
        }
    }
}
