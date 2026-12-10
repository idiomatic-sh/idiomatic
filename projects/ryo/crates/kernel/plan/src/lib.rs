#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
mod cases;
/// Expanded operator steps and reader adjacency inspected by passes and partition.
pub mod expansion;
mod kind_check;
/// Lowering, logical program merging, and typed query judgment.
pub mod lower;
/// File-local and cross-file cut analysis.
pub mod partition;
/// Marking passes over expanded steps.
pub mod passes;
mod typing;

pub use crate::lower::errors::{PlanError, RuleIdSchemaError};
pub use crate::lower::interface::Lower;
pub use crate::lower::service::{LowerEnv, LowerParts, LowerService};
pub use crate::lower::types::{
    BaseAlias, BindingNumber, BindingSlice, ContextEntry, ContextObservation, ContextTable,
    ContextValue, DeclaredShape, EmitSubject, GivenBase, JudgedQuery, LowerRequest,
    ObservationProducer, PackAlias, PackPrograms, PackRule, Plan, PlanEmit, PlanLoweringError,
    PlanRelation, PlannedRule, RelationSource, RuleContext, RuleEmit, RuleId, RuleRole, StepNodes,
    UnknownKind, UnplannedLine, UnplannedPack, UnplannedRule, WorkerRule, WrittenText,
};
pub use crate::partition::service::PartitionService;
pub use crate::partition::types::{
    BaseUse, Crossing, CrossingBound, CrossingKey, Cut, FileSlice, KeyBytes, NodeDemand, RuleCut,
    RuleSlice,
};
pub use crate::passes::service::PassesService;
