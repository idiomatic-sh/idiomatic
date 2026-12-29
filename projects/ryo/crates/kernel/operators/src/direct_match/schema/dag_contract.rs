//! Compile-time `DecisionDag` fusion contract types and coverage summary.
//!
//! All `DagAtom` predicates are extracted once in `dag_ir` and consumed exhaustively by
//! `DecisionDag` (`trie_splits::drain`), guaranteeing zero silent fallback to `VmProgram`.

use super::RuleOrdinal;
use ryo_table::table::types::Count;

/// Closed enum of local and structural predicate kinds contractually fused into `DecisionDag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DagRequiredOp {
    /// Single operator-tag check (`CheckTag` with `tags.len() == 1`).
    SingleTag,
    /// Bounded positive operator-spelling allow-set (`1..=8` spellings, no exclusions).
    ExactOp,
    /// Bounded positive exact source-text allow-set (1 group of `1..=64` non-empty words, no exclusions).
    ExactSource,
    /// Negated exact source-text set (`allow.is_empty() && !exclude.is_empty()`).
    NotInSource,
    /// Positive source-text prefix check (`CheckPrefix`).
    SourcePrefix,
    /// Negative source-text prefix check (`ExcludePrefix`).
    SourceExcludePrefix,
    /// Single source-text regex/affix check (`CheckRegex` with `matches.len() + excludes.len() == 1`).
    SingleSourceRegex,
    /// Exact, zero, `not in`, or regex/affix check on a DAG-supported syntax fact (`CheckFact`).
    DagFact,
    /// Positive direct node-only field hop (`FieldNode` / `FieldNodeMulti` with `StreamExists | ProbeExists`).
    DirectField,
    /// Closed direct unfielded node-only child existence/absence scan (`ChildAxis` with `<= 1` borrowed-text fact).
    ClosedChildScan,
}

/// One node-only leaf entry that stopped at a [`DagRequiredOp`] without reaching `DirectLeaf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnfusedDagOp {
    /// Owning zero-based rule ordinal.
    pub rule: RuleOrdinal,
    /// Zero-based clause index within the owning rule.
    pub clause_in_rule: Count,
    /// First unabsorbed `DagRequiredOp` where `DecisionDag` prefix verification stopped.
    pub op: DagRequiredOp,
}

/// Compile-time `DecisionDag` fusion coverage audit attached to [`super::ProgramProfile`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DagCoverageSummary {
    /// Leaf entries promoted to zero-VM `DirectLeaf` emission.
    pub direct_leaf_entries: Count,
    /// Leaf entries promoted to prefix-handoff `ResumeLeaf`.
    pub resume_leaf_entries: Count,
    /// Leaf entries remaining on full VM `Matcher` dispatch.
    pub matcher_leaf_entries: Count,
    /// Deduplicated node-only leaf stop sites whose first unabsorbed opcode is `DagRequired`.
    pub unfused_dag_required: Box<[UnfusedDagOp]>,
}

impl DagCoverageSummary {
    /// Create a zeroed `DecisionDag` coverage summary.
    #[inline]
    #[must_use = "returns a zeroed DAG coverage summary"]
    pub fn empty() -> Self {
        Self {
            direct_leaf_entries: Count(0),
            resume_leaf_entries: Count(0),
            matcher_leaf_entries: Count(0),
            unfused_dag_required: Box::new([]),
        }
    }
}
