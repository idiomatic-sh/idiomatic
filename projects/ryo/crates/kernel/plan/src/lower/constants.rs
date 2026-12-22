//! Constants and instrumentation identities owned by plan lowering.

use ryo_table::table::types::NameText;

/// Path separator passed to `CaptureArguments` when none is written in a query.
pub(crate) const CAPTURE_SEPARATOR: &str = "/";

/// Wire spelling for `PlanOutcome::Accepted`.
pub(crate) const OUTCOME_ACCEPTED: &[u8] = b"accepted";

/// Wire spelling for `PlanOutcome::Refused`.
pub(crate) const OUTCOME_REFUSED: &[u8] = b"refused";

/// Wire spelling for `PlanCount::RowsIn`.
pub(crate) const COUNT_ROWS_IN: &[u8] = b"rows_in";

/// Wire spelling for `PlanCount::RowsOut`.
pub(crate) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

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

/// Measuring point wire spelling for `PlanPoint::Lower`.
pub(crate) const POINT_LOWER: &[u8] = b"plan.lower";
/// Measuring point wire spelling for `PlanPoint::LowerPack`.
pub(crate) const POINT_LOWER_PACK: &[u8] = b"plan.lower.pack";
/// Measuring point wire spelling for `PlanPoint::Expansion`.
pub(crate) const POINT_EXPANSION: &[u8] = b"plan.expansion";
/// Measuring point wire spelling for `PlanPoint::Typing`.
pub(crate) const POINT_TYPING: &[u8] = b"plan.typing";
/// Measuring point wire spelling for `PlanPoint::PassUses`.
pub(crate) const POINT_PASS_USES: &[u8] = b"plan.passes.uses";
/// Measuring point wire spelling for `PlanPoint::PassSemijoins`.
pub(crate) const POINT_PASS_SEMIJOINS: &[u8] = b"plan.passes.semijoins";
/// Measuring point wire spelling for `PlanPoint::PassCounts`.
pub(crate) const POINT_PASS_COUNTS: &[u8] = b"plan.passes.counts";
/// Measuring point wire spelling for `PlanPoint::PassAxes`.
pub(crate) const POINT_PASS_AXES: &[u8] = b"plan.passes.axes";
/// Measuring point wire spelling for `PlanPoint::Partition`.
pub(crate) const POINT_PARTITION: &[u8] = b"plan.partition";
/// Measuring point wire spelling for `PlanPoint::KindCheck`.
pub(crate) const POINT_KIND_CHECK: &[u8] = b"plan.kind_check";
/// Measuring point wire spelling for `PlanPoint::Logical`.
pub(crate) const POINT_LOGICAL: &[u8] = b"plan.logical";
/// Measuring point wire spelling for `PlanPoint::Judge`.
pub(crate) const POINT_JUDGE: &[u8] = b"plan.judge";

/// Physical column ordinal of the unique key (`id`) in `TreeForm::Elements` and `TreeForm::Places`.
pub(crate) const TREE_ID_KEY_ORDINAL: u32 = 0_u32;
/// Physical column ordinal of the unique key (`child`) in `TreeForm::Edges`.
pub(crate) const TREE_EDGES_CHILD_KEY_ORDINAL: u32 = 1_u32;
/// Physical column ordinal of source spelling (`text`) in `TreeForm::Elements` (cost-isolated).
pub(crate) const TREE_ELEMENTS_TEXT_ORDINAL: u32 = 2_u32;
/// Physical column ordinals of line/column positions in `TreeForm::Places` (cost-isolated).
pub(crate) const TREE_PLACES_LINE_COL_ORDINALS: [u32; 4] = [3_u32, 4_u32, 7_u32, 8_u32];

/// Native column names of `Places` tree readings in native column order.
pub(crate) const PLACES_COLUMNS: &[NameText<'static>] = &[
    NameText("id"),
    NameText("file"),
    NameText("span"),
    NameText("start-line"),
    NameText("end-line"),
    NameText("start-byte"),
    NameText("end-byte"),
    NameText("start-column"),
    NameText("end-column"),
];

/// Native column names of `Edges` tree readings in native column order.
pub(crate) const EDGES_COLUMNS: &[NameText<'static>] = &[NameText("parent"), NameText("child")];

/// Native column names of `TokenLinks` tree readings in native column order.
pub(crate) const TOKEN_LINKS_COLUMNS: &[NameText<'static>] = &[
    NameText("source"),
    NameText("target"),
    NameText("link-kind"),
    NameText("file"),
    NameText("span"),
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

/// Crate-private instrumentation count names owned by `domain/plan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlanCount {
    /// `rows_in`.
    RowsIn,
    /// `rows_out`.
    RowsOut,
}

/// Crate-private instrumentation outcome names owned by `domain/plan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlanOutcome {
    /// `accepted`.
    Accepted,
    /// `refused`.
    Refused,
}

/// Prefix for an unknown edge field.
pub(crate) const ERR_FIELD_PREFIX: &str = "field `";
/// Middle phrase for an unknown edge field.
pub(crate) const ERR_FIELD_MID: &str = "` names no field of ";
