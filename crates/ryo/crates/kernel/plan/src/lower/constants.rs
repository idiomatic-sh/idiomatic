//! Constants and instrumentation identities owned by plan lowering.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};
use ryo_table::{NameText, table::service::name_literal};

/// Path separator passed to `CaptureArguments` when none is written in a query.
pub(crate) const CAPTURE_SEPARATOR: &str = "/";

/// Outcome recorded when lowering or judging accepts a rule or query.
pub(crate) const ACCEPTED: OutcomeName = outcome_literal(b"accepted");

/// Outcome recorded when lowering or judging refuses a rule or query.
pub(crate) const REFUSED: OutcomeName = outcome_literal(b"refused");

/// Measurement counter name for input quantities.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Measurement counter name for output quantities.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");

/// Synthetic rule identifier used when judging a standalone checked query.
pub(crate) const SYNTHETIC_QUERY: &str = "query";

/// Placeholder boolean text used for flag parameters during `judge`.
pub(crate) const PLACEHOLDER_TRUE: &str = "true";

/// Pack alias for the consuming rule in an observing-pack refusal.
pub(crate) const QUERY_PACK_ALIAS: &str = "query";

/// Pack alias prefix for producing rules in an observing-pack refusal.
pub(crate) const PRODUCER_ALIAS_PREFIX: &str = "producer ";

/// Prefix for `PlanLoweringError::Unread`.
pub(crate) const ERR_UNREAD: &str = "query not read: ";
/// Prefix for `PlanLoweringError::UnknownStep`.
pub(crate) const ERR_UNKNOWN_STEP: &str = "unknown step ";
/// Prefix for `PlanLoweringError::UnknownParameter`.
pub(crate) const ERR_UNKNOWN_PARAM: &str = "unknown parameter ";
/// Prefix for `PlanLoweringError::NotGiven`.
pub(crate) const ERR_NOT_GIVEN: &str = "no caller gives ";
/// Prefix for `PlanLoweringError::UnknownFragment`.
pub(crate) const ERR_UNKNOWN_FRAGMENT: &str = "no fragment ";
/// Prefix for `PlanLoweringError::RelationArgument`.
pub(crate) const ERR_RELATION_ARG: &str = "relation argument ";
/// Message for `PlanLoweringError::UnnamedColumn`.
pub(crate) const ERR_UNNAMED_COL: &str = "computed column without a name";
/// Prefix for `PlanLoweringError::OperatorArgument`.
pub(crate) const ERR_OP_PREFIX: &str = "operator ";
/// Separator for `PlanLoweringError::OperatorArgument`.
pub(crate) const ERR_OP_ARG_SEP: &str = ": argument ";
/// Separator between language names in `PlanError::UnknownKind`.
pub(crate) const LANG_SEP: &str = ", ";
/// Line separator between entries in `PlanError::UnplannedPack`.
pub(crate) const PACK_LINE_SEP: &str = "\n";
/// Prefix for each entry in `PlanError::UnplannedPack`.
pub(crate) const PACK_UNPLANNED_PREFIX: &str = "unplanned ";
/// Space separator after pack alias in `PlanError::UnplannedPack`.
pub(crate) const PACK_ALIAS_SPACE: &str = " ";
/// Prefix for `PlanError::Admission`.
pub(crate) const ERR_STEP_PREFIX: &str = "step ";
/// Separator for `PlanError::Admission`.
pub(crate) const ERR_STEP_SEP: &str = ": ";
/// Message for `PlanError::MissingEmit`.
pub(crate) const ERR_MISSING_EMIT: &str = "missing query emit";
/// Prefix for `PlanError::UnknownKind`.
pub(crate) const ERR_KIND_PREFIX: &str = "kind `";
/// Middle phrase for `PlanError::UnknownKind`.
pub(crate) const ERR_KIND_MID: &str = "` names no kind of ";
/// Prefix for `PlanError::Unplanned`.
pub(crate) const ERR_UNPLANNED_PREFIX: &str = "unplanned query ";

/// Measuring point name for `PlanPoint::Lower`.
pub(crate) const POINT_LOWER: PointName = point_literal(b"plan.lower");
/// Measuring point name for `PlanPoint::LowerPack`.
pub(crate) const POINT_LOWER_PACK: PointName = point_literal(b"plan.lower.pack");
/// Measuring point name for `PlanPoint::Expansion`.
pub(crate) const POINT_EXPANSION: PointName = point_literal(b"plan.expansion");
/// Measuring point name for `PlanPoint::Typing`.
pub(crate) const POINT_TYPING: PointName = point_literal(b"plan.typing");
/// Measuring point name for `PlanPoint::PassUses`.
pub(crate) const POINT_PASS_USES: PointName = point_literal(b"plan.passes.uses");
/// Measuring point name for `PlanPoint::PassSemijoins`.
pub(crate) const POINT_PASS_SEMIJOINS: PointName = point_literal(b"plan.passes.semijoins");
/// Measuring point name for `PlanPoint::PassCounts`.
pub(crate) const POINT_PASS_COUNTS: PointName = point_literal(b"plan.passes.counts");
/// Measuring point name for `PlanPoint::PassAxes`.
pub(crate) const POINT_PASS_AXES: PointName = point_literal(b"plan.passes.axes");
/// Measuring point name for `PlanPoint::Partition`.
pub(crate) const POINT_PARTITION: PointName = point_literal(b"plan.partition");
/// Measuring point name for `PlanPoint::KindCheck`.
pub(crate) const POINT_KIND_CHECK: PointName = point_literal(b"plan.kind_check");
/// Measuring point name for `PlanPoint::Logical`.
pub(crate) const POINT_LOGICAL: PointName = point_literal(b"plan.logical");
/// Measuring point name for `PlanPoint::Judge`.
pub(crate) const POINT_JUDGE: PointName = point_literal(b"plan.judge");

/// Native column names of `Places` tree readings in native column order.
pub(crate) const PLACES_COLUMNS: &[NameText<'static>] = &[
    name_literal(b"id"),
    name_literal(b"file"),
    name_literal(b"span"),
    name_literal(b"start-line"),
    name_literal(b"end-line"),
    name_literal(b"start-byte"),
    name_literal(b"end-byte"),
    name_literal(b"start-column"),
    name_literal(b"end-column"),
];

/// Native column names of `Edges` tree readings in native column order.
pub(crate) const EDGES_COLUMNS: &[NameText<'static>] =
    &[name_literal(b"parent"), name_literal(b"child")];

/// Native column names of `TokenLinks` tree readings in native column order.
pub(crate) const TOKEN_LINKS_COLUMNS: &[NameText<'static>] = &[
    name_literal(b"source"),
    name_literal(b"target"),
    name_literal(b"link-kind"),
    name_literal(b"file"),
    name_literal(b"span"),
];

/// Crate-private instrumentation points owned by `domain/plan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlanPoint {
    /// `plan.lower`: one full load.
    Lower,
    /// `plan.lower.pack`: one compatible catalog group.
    LowerPack,
    /// `plan.expansion`: numbered, hash-consed steps.
    Expansion,
    /// `plan.typing`: typed checks in `judge`.
    Typing,
    /// `plan.passes.uses`: reader and column use discovery.
    PassUses,
    /// `plan.passes.semijoins`: semijoin marking pass.
    PassSemijoins,
    /// `plan.passes.counts`: group-count marking pass.
    PassCounts,
    /// `plan.passes.axes`: axis and scalar-pushdown pass.
    PassAxes,
    /// `plan.partition`: one rule's cut and slice.
    Partition,
    /// `plan.kind_check`: syntax kind vocabulary check.
    KindCheck,
    /// `plan.logical`: worker logical program merge.
    Logical,
    /// `plan.judge`: full query judgment.
    Judge,
}
