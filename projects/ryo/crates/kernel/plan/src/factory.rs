//! Compose typing and lowering sessions borrowing the caller's recorder.

use crate::expansion::interface::Expand;
use crate::kind_check::interface::KindCheck;
use crate::lower::concepts::{canonical, merge};
use crate::lower::interface::CanonicalServicePort;
use crate::lower::interface::MergeServicePort;
use crate::lower::interface::{LowerServicePort, MergeSessionsServicePort};
use crate::lower::types::LowerParts;
use crate::partition::interface::Partition;
use crate::passes::interface::Passes;
use crate::typing::interface::TypingServicePort;

use crate::typing;
use crate::typing::concepts::calls::interface::CallsServicePort;
use crate::typing::concepts::select::interface::SelectServicePort;
use crate::typing::concepts::{
    calls, checks, conditions, graph, grouping, patterns, reshape, resolve, select,
};

use crate::typing_sessions::interface::{StatementTypingServicePort, TypingSessionsServicePort};
use instrumentation::Instruments;
use ryo_relations::catalog::interface::ResolveCatalog;
use ryo_relations::description::interface::DescribeColumns;
use ryo_relations::terms::interface::Terms;

/// Bind inputs for a planner component. The selected operation determines the contract.
#[must_use = "Select the planner component to construct."]
pub const fn new<T>(inputs: T) -> Planner<T> {
    Planner { inputs }
}

/// A construction scope holding only the caller's explicit inputs.
#[derive(Debug)]
pub struct Planner<T> {
    /// The dependencies supplied at construction.
    inputs: T,
}

impl<C, D, T, S> Planner<(C, D, T, S)>
where
    C: ResolveCatalog + Send + Sync,
    D: DescribeColumns + Send + Sync,
    T: Terms + Send + Sync,
    S: TypingSessionsServicePort,
{
    /// Bind catalog lookup, vocabulary checks and statement sessions.
    #[must_use = "The typing service must be used to validate a query."]
    pub fn typing(self) -> impl TypingServicePort {
        let (catalog, description, terms, sessions) = self.inputs;
        typing::factory::new(catalog, description, terms, sessions)
    }
}

impl<S, X, K, T, P, R, I> Planner<LowerParts<S, X, K, T, P, R, I>>
where
    S: MergeSessionsServicePort,
    X: Expand,
    K: KindCheck,
    T: TypingServicePort,
    P: Passes,
    R: Partition,
    I: Instruments,
{
    /// Bind the selected lowering graph.
    #[must_use = "Use the planner to lower or judge a query."]
    pub fn lower(self) -> impl LowerServicePort {
        crate::lower::factory::new(self.inputs)
    }
}

impl<'i, I: Instruments> Planner<&'i I> {
    /// Normalize aliases and expressions using the supplied recorder.
    #[must_use = "Pass the normalization service to a merge session."]
    pub fn canonical(self) -> impl CanonicalServicePort + Clone + 'i {
        canonical::factory::new(self.inputs)
    }
}

impl<'i, C, O, I, N> Planner<(&'i C, &'i O, &'i I, N)>
where
    C: ryo_relations::catalog::interface::Catalog,
    O: ryo_operators::OperatorCatalog,
    I: Instruments,
    N: CanonicalServicePort + Clone,
{
    /// Merge logical programs with the selected normalization service.
    #[must_use = "Use this service to normalize or merge the selected rules."]
    pub fn merge(self) -> impl MergeServicePort {
        let (catalog, operators, instruments, normalization) = self.inputs;
        merge::factory::new(catalog, operators, instruments, normalization)
    }
}

impl<I: Instruments> Planner<I> {
    /// Bind statement sessions to the selected recorder before constructing a type checker.
    #[must_use = "Pass the chosen sessions into the typing service."]
    pub fn sessions(self) -> impl TypingSessionsServicePort<Instruments = I> {
        crate::typing_sessions::factory::new(self.inputs, statements)
    }
}

/// Bind a statement graph borrowing the recorder selected for this session.
pub(crate) fn statements(instruments: &impl Instruments) -> impl StatementTypingServicePort {
    typing::concepts::statement_typing::factory::new(
        instruments,
        select(instruments),
        calls(instruments),
        checks::factory::new(instruments),
    )
}

/// Bind select source resolution and condition typing to the same recorder.
pub(crate) fn select(instruments: &impl Instruments) -> impl SelectServicePort {
    select::factory::new(
        instruments,
        resolve::factory::new(instruments),
        conditions::factory::new(instruments),
    )
}

/// Bind all operator families for one dispatch table.
pub(crate) fn calls(instruments: &impl Instruments) -> impl CallsServicePort {
    calls::factory::new(
        instruments,
        graph::factory::new(instruments),
        grouping::factory::new(instruments),
        patterns::factory::new(instruments),
        reshape::factory::new(instruments),
    )
}
