//! Refusal errors retained per rule across load and bind.

use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_plan::lower::errors::PlanError;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::parse::types::UnreadFragment;

/// Why a rule cannot run, kept per rule across load and bind.
#[derive(Clone, Debug, thiserror::Error)]
pub enum RuleRefusal {
    /// The requested ordinal, binding, step, or coverage slice has no recorded value.
    #[error("the requested program record is missing")]
    MissingRecord,
    /// An operator refused a step at load or bind time.
    #[error("{0}")]
    Operator(#[source] OperatorFault),
    /// Plan refused to lower the rule.
    #[error("{0}")]
    Plan(PlanError),
    /// A file-scoped declared relation was not supplied by the bound language.
    #[error("no reader declares file relation {}", .name.as_ref())]
    UnknownRelation {
        /// The undeclared relation name.
        name: RelationName,
    },
    /// A project-scoped relation was reached without closed project facts.
    #[error("{} needs closed project facts", .name.as_ref())]
    ProjectFacts {
        /// The project-scoped relation name.
        name: RelationName,
    },
    /// A bound rule had no prepared engine schema for the language.
    #[error("no engine schema")]
    NoEngineSchema,
    /// A module fragment failed to parse before lowering.
    #[error("{0}")]
    Module(UnreadFragment),
}
