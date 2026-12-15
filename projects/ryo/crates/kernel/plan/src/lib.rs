#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
mod cases;
/// Expanded operator steps and reader adjacency inspected by passes and partition.
pub mod expansion;
/// Construct typing, lowering, merge and normalization services with caller-selected inputs.
pub mod factory;
/// Syntax kind vocabulary checking over lowered steps.
pub mod kind_check;
/// Lowering, logical program merging, and typed query judgment.
pub mod lower;
/// File-local and cross-file cut analysis.
pub mod partition;
/// Marking passes over expanded steps.
pub mod passes;
/// Typed validation run by `LowerServicePort::judge`.
pub mod typing;
/// Select statement sessions and their shared recorder for typed checking.
pub mod typing_sessions;

pub use crate::expansion::concepts::arguments::interface::ReadArguments;
pub use crate::expansion::concepts::arguments::service::ArgumentsService;
pub use crate::expansion::concepts::captures::interface::ParseCaptures;
pub use crate::expansion::concepts::deduplication::interface::DeduplicateArguments;
pub use crate::expansion::concepts::operators::interface::BuildOperatorCall;
pub use crate::expansion::concepts::operators::service::OperatorsService;
pub use crate::expansion::concepts::parsers::interface::ParseArguments;
pub use crate::expansion::concepts::parsers::service::ParsersService;
pub use crate::expansion::concepts::state::types::{
    ArgKey, ArgKeyRef, GivenArgPresence, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
pub use crate::expansion::concepts::text_ops::interface::BuildTextCall;
pub use crate::expansion::concepts::text_ops::service::TextOpsService;
pub use crate::expansion::service::ExpansionService;
pub use crate::kind_check::service::KindCheckService;
pub use crate::partition::service::PartitionService;
pub use crate::passes::service::PassesService;

// The shared planner assembly is available to all unit tests in this crate.
#[cfg(test)]
mod cases_test;
#[cfg(test)]
pub(crate) use cases_test::lower_fixture;
