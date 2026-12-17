//! Construct the component behind its contract.
use super::interface::CompletenessServicePort;
use super::interface::SessionServicePort;
use super::service::CompletenessService;
use super::service::RestrictionReader;
use instrumentation::Instruments;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::file_run::interface::FileRunServicePort;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Bind the selected recorder for classification.
pub fn new<I>(instruments: I) -> impl CompletenessServicePort + Clone
where
    I: Instruments,
{
    CompletenessService::new(instruments)
}

impl<
    S: WorkerTablesServicePort,
    P,
    R: RunServicePort<S>,
    Op,
    Input: PlanInputsServicePort<S>,
    Context: FileResourcesServicePort,
> SessionServicePort<S> for RestrictionReader<'_, P, R, Op, Input, Context>
{
    fn session<'a>(&'a mut self) -> impl FileRunServicePort<Table = S::Table> + 'a
    where
        S: 'a,
    {
        ryo_operators::file_run::factory::new(self.runner, self.inputs, self.resources)
    }
}
