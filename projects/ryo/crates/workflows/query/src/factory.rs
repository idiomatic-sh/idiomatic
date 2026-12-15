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

impl<S: crate::SchedulerOutboundPort, I: instrumentation::Instruments> Query<(S, I)> {
    /// Dispatch the engine's cross-file jobs through the selected scheduler and recorder.
    ///
    /// The concrete service stays inside this workflow.
    ///
    /// ```compile_fail,E0603
    /// use ryo_query::application::spread::service::SpreadService;
    /// ```
    #[must_use = "Supply this spread to the cross-file engine."]
    pub fn spread<T>(self) -> impl ryo_engine::CrossFileSpread<T>
    where
        T: ryo_table::Tables,
    {
        let (scheduler, instruments) = self.inputs;
        crate::application::spread::factory::new(scheduler, instruments)
    }
}
