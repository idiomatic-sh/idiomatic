//! Compose typing and lowering sessions borrowing the caller's recorder.
use crate::arguments::interface::ArgumentsServicePort;
use crate::captures::interface::CapturesServicePort;
use crate::deduplication::interface::DeduplicationServicePort;
use crate::expansion::concepts as expansion;
use crate::expansion::interface::{ExpansionParts, ExpansionServicePort};
use crate::operators::interface::OperatorsServicePort;
use crate::parsers::interface::ParsersServicePort;
use crate::text_ops::interface::TextOpsServicePort;

use crate::kind_check::interface::KindCheck;
use crate::lower::concepts::{canonical, merge};
use crate::lower::interface::{
    CanonicalServicePort, LowerServicePort, MergeServicePort, MergeSessionsServicePort,
};
use crate::lower::types::LowerParts;
use crate::partition::concepts::crossings::interface::CrossingsServicePort;
use crate::partition::concepts::demand::interface::DemandServicePort;
use crate::partition::concepts::locality::interface::LocalityServicePort;
use crate::partition::concepts::pushdown::interface::PushdownServicePort;
use crate::partition::interface::PartitionServicePort;
use crate::passes::concepts::{axis_marks, plan_expressions, reachability, select_marks};
use crate::passes::interface::PassesServicePort;
use crate::typing;
use crate::typing::concepts::calls::interface::CallsServicePort;
use crate::typing::concepts::select::interface::SelectServicePort;
use crate::typing::concepts::{
    calls, checks, conditions, graph, grouping, patterns, reshape, resolve, select,
};
use crate::typing::interface::TypingServicePort;
use crate::typing_sessions::interface::{StatementTypingServicePort, TypingSessionsServicePort};
use instrumentation::Instruments;
use ryo_operators::OperatorCatalog;
use ryo_relations::catalog::interface::{Catalog, CatalogServicePort};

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

impl<C, S> Planner<(C, S)>
where
    C: CatalogServicePort + Send + Sync,
    S: TypingSessionsServicePort,
{
    /// Bind catalog lookup, vocabulary checks and statement sessions.
    #[must_use = "The typing service must be used to validate a query."]
    pub fn typing(self) -> impl TypingServicePort {
        let (catalog, sessions) = self.inputs;
        let description = catalog.description();
        let terms = catalog.terms();
        typing::factory::new(catalog, description, terms, sessions)
    }
}

impl<S, X, K, T, P, R, I> Planner<LowerParts<S, X, K, T, P, R, I>>
where
    S: MergeSessionsServicePort,
    X: ExpansionServicePort,
    K: KindCheck,
    T: TypingServicePort,
    P: PassesServicePort,
    R: PartitionServicePort,
    I: Instruments,
{
    /// Bind the selected lowering graph.
    #[must_use = "Use the planner to lower or judge a query."]
    pub fn lower(self) -> impl LowerServicePort {
        let cut_filters = pushdown(self.inputs.instruments.clone());
        crate::lower::factory::new(self.inputs, cut_filters)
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
    C: Catalog,
    O: OperatorCatalog,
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
    /// Select primitive argument reading and duplicate resolution.
    #[must_use = "Supply the reader to the chosen parser and expansion graph."]
    pub fn arguments(self) -> impl ArgumentsServicePort + DeduplicationServicePort + Clone {
        crate::arguments::factory::new(self.inputs)
    }

    /// Bind all marking passes to the same recorder and analysis services.
    #[must_use = "Pass the marking graph to the lowerer."]
    pub fn passes(self) -> impl PassesServicePort {
        let kit = self.inputs;
        let expressions = plan_expressions::factory::new(kit.clone());
        let analysis = reachability::factory::new(kit.clone(), expressions.clone());
        let axes = axis_marks::factory::new(kit.clone(), expressions.clone(), analysis.clone());
        let selects = select_marks::factory::new(kit.clone(), analysis);
        crate::passes::factory::new(kit, expressions, axes, selects)
    }

    /// Bind file locality, project requirements and rule cuts to the same recorder.
    #[must_use = "Pass the partitioner to the lowerer."]
    pub fn partition(self) -> impl PartitionServicePort {
        let instruments = self.inputs;
        crate::partition::factory::new(
            instruments.clone(),
            locality(instruments.clone()),
            crate::partition::concepts::anchors::factory::new(instruments.clone()),
            crossings(instruments.clone()),
        )
    }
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

/// Wire the crossings policy and its direct collaborators.
pub(crate) fn crossings(instruments: impl Instruments) -> impl CrossingsServicePort {
    crate::partition::concepts::crossings::factory::new(
        instruments.clone(),
        demand(instruments.clone()),
        crate::partition::concepts::columns::factory::new(instruments.clone()),
        crate::partition::concepts::filters::factory::new(instruments),
    )
}

/// Wire the demand policy and its direct collaborators.
pub(crate) fn demand(instruments: impl Instruments) -> impl DemandServicePort {
    crate::partition::concepts::demand::factory::new(
        instruments.clone(),
        crate::partition::concepts::origin::factory::new(instruments),
    )
}

/// Wire the locality policy and its direct collaborators.
pub(crate) fn locality(instruments: impl Instruments) -> impl LocalityServicePort {
    crate::partition::concepts::locality::factory::new(
        instruments.clone(),
        crate::partition::concepts::subtree::factory::new(instruments.clone()),
        crate::partition::concepts::classify::factory::new(instruments),
    )
}

/// Wire the pushdown policy and its direct collaborators.
pub(crate) fn pushdown(instruments: impl Instruments) -> impl PushdownServicePort {
    crate::partition::concepts::pushdown::factory::new(instruments.clone(), locality(instruments))
}

impl<A: ArgumentsServicePort + Clone, I: Instruments> Planner<(A, I)> {
    /// Bind structured and capture parsing to the selected primitive reader.
    #[must_use = "Supply these parsers when constructing the operator builder."]
    pub fn parsers(self) -> impl ParsersServicePort + CapturesServicePort + Clone {
        let (arguments, kit) = self.inputs;
        crate::parsers::factory::new(arguments, kit)
    }
}
impl<A: ArgumentsServicePort + Clone, P: CapturesServicePort + Clone, I: Instruments>
    Planner<(A, P, I)>
{
    /// Bind text operators to the selected capture policy.
    #[must_use = "Supply this builder to operator construction."]
    pub fn text_ops(self) -> impl TextOpsServicePort + Clone {
        let (arguments, parsers, kit) = self.inputs;
        crate::text_ops::factory::new(arguments, parsers, kit)
    }
}
impl<A: ArgumentsServicePort, P: ParsersServicePort, T: TextOpsServicePort, I: Instruments>
    Planner<(A, P, T, I)>
{
    /// Bind operation decoding to the selected readers and text builder.
    #[must_use = "Supply this builder to pack expansion."]
    pub fn operator_calls(self) -> impl OperatorsServicePort {
        let (arguments, parsers, text, kit) = self.inputs;
        crate::operators::factory::new(arguments, parsers, text, kit)
    }
}
impl<C, O, A, B, I> Planner<(C, O, A, B, I)>
where
    C: Catalog + Send + Sync,
    O: OperatorCatalog + Send + Sync,
    A: DeduplicationServicePort,
    B: OperatorsServicePort,
    I: Instruments,
{
    /// Bind the pack expander to the selected catalogs, argument policy, operator builder and recorder.
    #[must_use = "Supply this expansion graph to the lowerer."]
    pub fn expansion(self) -> impl ExpansionServicePort {
        let (catalog, operators, arguments, calls, kit) = self.inputs;
        let conditions = expansion::select_conditions::factory::new(kit.clone());
        let scopes = expansion::state::factory::new(kit.clone());
        let fragments = expansion::fragment_statements::factory::new(
            kit.clone(),
            conditions.clone(),
            scopes.clone(),
        );
        let parts = ExpansionParts {
            relations: expansion::relations::factory::new(catalog, kit.clone()),
            pack: expansion::pack::factory::new(kit.clone(), scopes.clone()),
            fragments: fragments.clone(),
            conditions: conditions.clone(),
            joins: expansion::join::factory::new(kit.clone(), conditions, fragments),
            scopes,
        };
        crate::expansion::factory::new(parts, operators, arguments, calls, kit)
    }
}
