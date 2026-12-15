//! Bind caller-selected dependencies for query operations.

/// Select the query component to construct from these inputs.
#[must_use = "Select the query component to construct."]
pub const fn new<T>(inputs: T) -> Query<T> {
    Query { inputs }
}

/// A construction scope holding only the caller's explicit inputs.
#[derive(Debug)]
pub struct Query<T> {
    /// The dependencies supplied at construction.
    inputs: T,
}

impl<M, I> Query<(M, crate::MemoryBytes, I)>
where
    M: crate::MemoryOutboundPort,
    I: instrumentation::Instruments,
{
    /// Check resident memory against the cap captured by the caller for this run.
    ///
    /// The implementation stays private to the query workflow.
    ///
    /// ```compile_fail,E0603
    /// use ryo_query::application::budget::service::BudgetService;
    /// ```
    #[must_use = "Supply this budget to the cross-file engine."]
    pub fn budget(self) -> impl ryo_engine::RuleBudget {
        let (memory, limit, kit) = self.inputs;
        crate::application::budget::factory::new(memory, limit, kit)
    }
}
