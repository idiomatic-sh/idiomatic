//! Collaborator bundle for judging a standalone checked query.

/// Collaborator references needed to judge one standalone checked query.
pub(crate) struct JudgeDeps<'a, Cmp, Cat, Desc, Trm, Ops, Pas, Inst> {
    /// Comparison binder for kind checks.
    pub compare: &'a Cmp,
    /// Built-in relation catalog.
    pub catalog: &'a Cat,
    /// Column vocabulary descriptions.
    pub description: &'a Desc,
    /// Closed vocabulary terms.
    pub terms: &'a Trm,
    /// Operator catalog.
    pub operators: &'a Ops,
    /// Marking passes service.
    pub passes: &'a Pas,
    /// Measuring adapter.
    pub instruments: &'a Inst,
}
