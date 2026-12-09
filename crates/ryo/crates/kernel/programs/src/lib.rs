#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Bind prepared programs to a language and owner dictionary before workers start.
pub mod bind;
/// Shared unit-test helpers and local collaborator doubles.
#[cfg(test)]
mod cases;
/// Load compatible rule groups into shared prepared programs, admission, and coverage.
pub mod load;

pub use crate::bind::interface::Bind;
pub use crate::bind::service::BindService;
pub use crate::bind::types::{
    BindEntry, BindLanguage, BindRequest, BoundCrossing, BoundEmit, BoundKey, BoundPrograms,
    BoundRule, FilledRead, InputSource, RuleReads, TreeNeed,
};
pub use crate::load::interface::Load;
pub use crate::load::service::LoadService;
pub use crate::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LinkedLanguage,
    LoadEntry, LoadRequest, LoadedRules, PackSource, Parameter, ProgramBase, Programs, RefusedRule,
    RelationSupply, RuleCoverage, RuleRefusal, RuleSource, Supply,
};
