#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Bind prepared programs to a language and owner dictionary before workers start.
pub mod bind;
/// Shared unit-test helpers and local collaborator doubles.
#[cfg(test)]
mod cases;
/// Load compatible rule groups into shared prepared programs, admission, and coverage.
pub mod load;
/// Write and restore rule catalogs using a caller-selected plan codec.
pub mod program_snapshot;
/// Select a single program graph from caller-provided dependencies.
pub mod selection;

pub use crate::bind::service::{
    bindings, bound_programs, crossings, cut as bound_cut, emit as bound_emit, gate_reads, input,
    node, plan as bound_plan, reads,
};
pub use crate::bind::types::{
    BindEntry, BindLanguage, BindRequest, BoundCrossing, BoundEmit, BoundKey, BoundPrograms,
    BoundRule, FilledRead, GateReads, InputSource, RuleReads, TreeNeed,
};
pub use crate::program_snapshot::types::{
    AdmittedRecordSnapshot, BindingNodesEntry, CompactCatalogSnapshot, CompactPlannedRuleSnapshot,
    LoadedRuleBindingSnapshot, OptionalRuleCut, OptionalSharedPlan, PlanLocationSnapshot,
    PlanPoolId, ProgramsRestoreFault, ProgramsSnapshot, ProgramsSnapshotFault, RuleIndexEntry,
    SharedLoadedPlanSnapshot, SnapshotStepIndex,
};
/// Construct a loader from the caller’s parser, planner, vocabulary and recorder.
pub mod factory;
pub use crate::load::service::{
    absent_word, admission, bases, coverage, cut as program_cut, emit as program_emit, hosted,
    plan as program_plan, programs, symbols,
};
pub use crate::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LinkedLanguage,
    LoadEntry, LoadRequest, LoadedRules, PackSource, Parameter, ProgramBase, Programs, RefusedRule,
    RelationSupply, RuleCoverage, RuleRefusal, RuleSource, Supply,
};

// The shared planner assembly is available to all unit tests in this crate.
#[cfg(test)]
mod cases_test;
#[cfg(test)]
pub(crate) use cases_test::lower_fixture;
