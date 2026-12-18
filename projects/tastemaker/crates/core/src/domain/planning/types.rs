//! The types of the `planning` concept: plain data, public fields and derives, with no constructor and no inherent impl.

/// A fixture's project planned: the plan of its lint calls, and what preparing it found.
pub(crate) struct ProjectPlan {
    /// The plan of the lint calls.
    pub plan: tastemaker_values::domain::applications::types::Plan,
    /// What preparing it found.
    pub findings: Vec<tastemaker_values::domain::findings::types::Finding>,
}

/// Whether a rule or check id matches a `--rule` selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RuleMatch {
    /// The id matches.
    Selected,
    /// The id does not match.
    Skipped,
}

/// One `--rule` pattern, matching an exact printed id or a trailing `/<pattern>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RulePattern<'a>(pub &'a str);
