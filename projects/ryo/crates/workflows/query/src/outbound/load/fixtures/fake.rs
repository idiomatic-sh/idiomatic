//! In-memory fake of the `load` port and test kernel wiring for `load` unit tests.
use super::super::interface::LoadOutboundPort;
use super::super::types::LoadGroups;
use instrumentation::{Instruments, Off};
use ryo_operators as ops;
use ryo_operators::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::kernel_prepare::interface::{
    KernelPrepareServicePort, OperatorShapeServicePort,
};
use ryo_operators::kernel_prepare::types::PreparedStep;
use ryo_operators::kernels::concepts::recipe_binding::interface::RecipeBindingServicePort;
use ryo_operators::kernels::types::SelectionPolicies;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use ryo_operators::prepare::concepts::{
    demands, graph_binding, logical_program, prefix_anchors, prefix_compilation, prefix_expand,
    prefix_fields, prefix_joins, prefix_pattern_snapshot, prefix_patterns, prefix_predicates,
    prefix_probes, prefix_semijoins, prefix_snapshot, step_snapshot, stop_meta, subgraph,
};
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::scalar_bindings::interface::ScalarBindingsServicePort;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::expansion::concepts as ex;
use ryo_plan::expansion::interface::ExpansionParts;
use ryo_plan::lower::concepts as low;
use ryo_plan::lower::concepts::merge::interface::MergePasses;
use ryo_plan::lower::interface::{LowerServicePort, LowerStages};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::partition::concepts as cut;
use ryo_plan::partition::interface::PartitionServicePort;
use ryo_plan::passes::concepts::{axis_marks, plan_expressions, reachability, select_marks};
use ryo_plan::statement_typing::interface::StatementTypingServicePort;
use ryo_plan::typing::concepts as ty;
use ryo_programs::load::concepts::{admission, assembly, catalog_parse};
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::{LoadedRules, ProgramParts, Programs};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{
    CatalogField, Column, ColumnKeyness, ColumnLookup, Expansions, FactForm, NameRef, NodeExtent,
    Relation, RelationLookup, RowScope, SourceLookup, TreeCoverage, TreeReading,
};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::description::types::HostKind;
use ryo_relations::form::interface::FormServicePort;
use ryo_relations::row_writer::interface::RowWriterServicePort;
use ryo_relations::terms::interface::TermsServicePort;
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, Count};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Builds a fresh symbol interner bound to `kit`.
pub(crate) fn dictionaries<I: Instruments>(kit: I) -> impl InternServicePort<Instruments = I> {
    let history = ryo_symbols::history::factory::new(kit.clone());
    let lookup = ryo_symbols::lookup::factory::new(kit.clone(), history);
    ryo_symbols::factory::new(kit, lookup)
}

/// Builds a fresh relation-terms vocabulary service bound to `kit`.
pub(crate) fn terms<I: Instruments>(kit: I) -> impl TermsServicePort + Send + Sync + Clone {
    ryo_relations::terms::factory::new(
        kit.clone(),
        ryo_relations::terms::collections::vocabularies::declaration_kind::factory::new(
            kit.clone(),
        ),
        ryo_relations::terms::collections::vocabularies::parameter_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::value_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::mapping_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_origin::factory::new(kit),
    )
}

/// Builds a fresh relation catalog service bound to `kit`.
pub(crate) fn catalog<I: Instruments>(kit: I) -> impl CatalogServicePort + Send + Sync {
    let description = ryo_relations::description::factory::new(kit.clone());
    let vocab = terms(kit.clone());
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    ryo_relations::factory::new(description, vocab, cells, writer, form, kit)
}

/// Cloneable `Arc`-backed [`CatalogServicePort`] wrapper for test codecs needing `Clone`.
pub(crate) struct SharedCatalog<C>(Arc<C>);

impl<C> Clone for SharedCatalog<C> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<C: CatalogServicePort + Send + Sync> CatalogServicePort for SharedCatalog<C> {
    fn cells(&self) -> impl CellsServicePort + Clone + Send + Sync + use<C> {
        self.0.cells()
    }
    fn row_writer(&self) -> impl RowWriterServicePort + Clone + Send + Sync + use<C> {
        self.0.row_writer()
    }
    fn form(&self) -> impl FormServicePort + Clone + Send + Sync + use<C> {
        self.0.form()
    }
    fn all(&self) -> &'static [Relation] {
        self.0.all()
    }
    fn name(&self, relation: Relation) -> NameRef<'static> {
        self.0.name(relation)
    }
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup {
        self.0.relation_named(text)
    }
    fn relation_of(&self, column: Column) -> Relation {
        self.0.relation_of(column)
    }
    fn columns(&self, relation: Relation) -> &'static [Column] {
        self.0.columns(relation)
    }
    fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup {
        self.0.column_named(relation, text)
    }
    fn column_name(&self, column: Column) -> NameRef<'static> {
        self.0.column_name(column)
    }
    fn kinds(&self, relation: Relation) -> &'static [CellKind] {
        self.0.kinds(relation)
    }
    fn kind(&self, column: Column) -> CellKind {
        self.0.kind(column)
    }
    fn number_of(&self, relation: Relation) -> Count {
        self.0.number_of(relation)
    }
    fn scope_of(&self, relation: Relation) -> RowScope {
        self.0.scope_of(relation)
    }
    fn fact_form(&self, relation: Relation) -> FactForm {
        self.0.fact_form(relation)
    }
    fn key_columns(&self, relation: Relation) -> &'static [Column] {
        self.0.key_columns(relation)
    }
    fn is_key(&self, column: Column) -> ColumnKeyness {
        self.0.is_key(column)
    }
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent {
        self.0.effective_extent(extent, expansions)
    }
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage {
        self.0.covers_own_tree_for(relation, expansions)
    }
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.0.tree_reading(relation)
    }
    fn host_cell_kind(&self, kind: HostKind) -> CellKind {
        self.0.host_cell_kind(kind)
    }
    fn resolve(&self, name: NameRef<'_>) -> SourceLookup {
        self.0.resolve(name)
    }
    fn declared_fields(&self, relation: Relation) -> &'static [Column] {
        self.0.declared_fields(relation)
    }
    fn field(&self, column: Column) -> CatalogField {
        self.0.field(column)
    }
    fn description(&self) -> impl DescriptionServicePort + Send + Sync + use<C> {
        self.0.description()
    }
    fn terms(&self) -> impl TermsServicePort + Send + Sync + use<C> {
        self.0.terms()
    }
}

/// Builds a cloneable shared relation catalog for test codecs.
pub(crate) fn shared_catalog<I: Instruments>(
    kit: I,
) -> impl CatalogServicePort + Clone + Send + Sync {
    SharedCatalog(Arc::new(catalog(kit)))
}

/// Builds a real operator comparison service for test lowering and preparation.
fn compare<I: Instruments>(
    kit: I,
) -> impl CompareServicePort
+ Send
+ Sync
+ Clone
+ EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection: ScalarSelectionServicePort + Clone + Send + Sync> {
    let items = ops::scalar_selection::factory::new(kit.clone());
    let patterns = ops::compare::concepts::glob_pattern::factory::new(kit.clone());
    let globs = ops::compare::concepts::glob_matching::factory::new(kit.clone(), patterns);
    let scalar = ops::compare::concepts::scalar_evaluation::factory::new(kit.clone(), items);
    ops::compare::factory::new(
        ops::compare::concepts::evaluation_binding::factory::new(scalar, globs, kit.clone()),
        kit,
    )
}

/// Test adapter bridging [`RecipeBindingServicePort`] to kernel preparation traits.
#[derive(Clone)]
struct TestRecipes<R>(R);

impl<R: RecipeBindingServicePort> OperatorShapeServicePort<OperatorCall> for TestRecipes<R> {
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.0.shape_of(call, inputs)
    }
}

impl<R: RecipeBindingServicePort> KernelPrepareServicePort for TestRecipes<R> {
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.0.bind(program, node, inputs, kind_words, symbols)
    }
}

/// Builds a real operator catalog for test lowering.
fn operators<I: Instruments>(kit: I) -> impl OperatorCatalogServicePort + Send + Sync {
    ops::operator_catalog::factory::new(operator_bindings::factory::new(kit.clone()), kit)
}

/// Builds a real prefix compiler for test preparation.
fn prefix_compiler<I: Instruments, W: InternServicePort>(
    words: W,
    kit: I,
) -> impl PrefixCompilationServicePort + Sync {
    let fields = prefix_fields::factory::new(kit.clone());
    let predicates = prefix_predicates::factory::new(kit.clone());
    let patterns = prefix_patterns::factory::new(
        kit.clone(),
        words.clone(),
        predicates.clone(),
        fields.clone(),
    );
    let anchors = prefix_anchors::factory::new(kit.clone(), fields);
    let probes = prefix_probes::factory::new(kit.clone());
    let semijoins = prefix_semijoins::factory::new(kit.clone(), patterns.clone(), probes.clone());
    let joins = prefix_joins::factory::new(kit.clone(), patterns.clone(), semijoins.clone());
    let expand = prefix_expand::factory::new(kit.clone(), words, predicates, anchors.clone());
    prefix_compilation::factory::new(kit, patterns, anchors, probes, semijoins, joins, expand)
}

/// Builds a real prepare service for test loading.
fn prepare<I: Instruments>(words: impl InternServicePort, kit: I) -> impl PrepareServicePort {
    let op_cat = ops::operator_catalog::factory::new(
        operator_bindings::factory::new(kit.clone()),
        kit.clone(),
    );
    let recipes = ops::kernels::concepts::recipe_binding::factory::new(
        &op_cat,
        compare(kit.clone()),
        ops::compare::concepts::binding::factory::new(kit.clone(), words.clone()),
        kit.clone(),
        SelectionPolicies {
            planner: ops::operator_catalog::concepts::select_execution::factory::new(kit.clone()),
            access: ops::kernels::concepts::selection_access::factory::new(kit.clone()),
        },
        ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
    );
    ops::prepare::factory::new(
        graph_binding::factory::new(
            TestRecipes(recipes),
            demands::factory::new(words.clone(), kit.clone()),
            catalog(kit.clone()),
            kit.clone(),
        ),
        stop_meta::factory::new(kit.clone()),
        subgraph::factory::new(kit.clone()),
        prefix_compiler(words, kit.clone()),
        kit,
    )
}

/// Builds a real RyoQL parser for test loading.
fn parse<I: Instruments>(kit: I) -> impl ParseServicePort {
    let grammar = ryo_ryoql::program_text::factory::new(
        ryo_ryoql::program_line::factory::new(
            ryo_ryoql::query_syntax::factory::new(
                ryo_ryoql::query_tokens::factory::new(kit.clone()),
                kit.clone(),
            ),
            ryo_ryoql::query_tokens::factory::new(kit.clone()),
            kit.clone(),
        ),
        ryo_ryoql::program::factory::new(kit.clone()),
        kit.clone(),
    );
    let syntax = ryo_ryoql::ryo_ql_syntax::factory::new(grammar, kit.clone());
    ryo_ryoql::factory::new(syntax, kit)
}

/// Builds statement typing for test lowering.
fn statement_typing<I: Instruments>(kit: I) -> impl StatementTypingServicePort {
    let checks = || ty::checks::factory::new(kit.clone());
    let resolve = || ty::resolve::factory::new(checks(), kit.clone());
    let cond = ty::condition_typing::factory::new(checks(), kit.clone());
    let select = ty::select::factory::new(checks(), kit.clone(), resolve(), cond);
    let calls = ty::calls::factory::new(
        checks(),
        resolve(),
        kit.clone(),
        ty::graph::factory::new(checks(), resolve(), kit.clone()),
        ty::grouping::factory::new(checks(), resolve(), kit.clone()),
        ty::pattern_typing::factory::new(checks(), resolve(), kit.clone()),
        ty::reshape::factory::new(checks(), resolve(), kit.clone()),
    );
    ryo_plan::statement_typing::factory::new(resolve(), kit, select, calls, checks())
}

/// Builds rule partitioning for test lowering.
fn partition<I: Instruments>(kit: I) -> impl PartitionServicePort {
    let cols = || cut::columns::factory::new(kit.clone());
    let anchors = || cut::anchors::factory::new(cols(), kit.clone());
    let subtree = || cut::subtree::factory::new(cols(), kit.clone());
    let classify = cut::classify::factory::new(anchors(), cols(), subtree(), kit.clone());
    let locality = cut::locality::factory::new(anchors(), cols(), kit.clone(), subtree(), classify);
    let origin = cut::origin::factory::new(cols(), kit.clone());
    let demand = cut::partition_demand::factory::new(cols(), kit.clone(), origin);
    let filters = cut::filters::factory::new(cols(), kit.clone());
    let crossings = cut::crossings::factory::new(anchors(), kit.clone(), demand, cols(), filters);
    ryo_plan::partition::factory::new(cols(), kit, locality, anchors(), crossings)
}

/// Builds a real planner lowering service for test loading.
fn lower<I: Instruments>(kit: I) -> impl LowerServicePort {
    let normalization = low::canonical::factory::new(kit.clone());
    let split = || low::split::factory::new(ex::state::factory::new(kit.clone()), kit.clone());
    let merge = low::merge::factory::new(
        ex::state::factory::new(kit.clone()),
        MergePasses {
            bases: low::projection_bases::factory::new(catalog(kit.clone()), kit.clone()),
            widening: low::cse::factory::new(kit.clone(), normalization.clone()),
            interner: low::step_intern::factory::new(kit.clone(), normalization.clone()),
            projections: low::unfold::factory::new(kit.clone(), normalization.clone()),
            split: split(),
        },
        operators(kit.clone()),
        kit.clone(),
        normalization.clone(),
    );
    let arguments = ryo_plan::arguments::factory::new(kit.clone());
    let parsers = ryo_plan::parsers::factory::new(arguments.clone(), kit.clone());
    let text = ryo_plan::text_ops::factory::new(arguments.clone(), parsers.clone(), kit.clone());
    let calls = ryo_plan::operators::factory::new(arguments.clone(), parsers, text, kit.clone());
    let conditions = ex::select_conditions::factory::new(kit.clone());
    let scopes = ex::state::factory::new(kit.clone());
    let fragments =
        ex::fragment_statements::factory::new(kit.clone(), conditions.clone(), scopes.clone());
    let expand = ryo_plan::expansion::factory::new(
        ExpansionParts {
            relations: ex::relations::factory::new(catalog(kit.clone()), kit.clone()),
            pack: ex::pack::factory::new(kit.clone(), scopes.clone()),
            fragments: fragments.clone(),
            conditions: conditions.clone(),
            joins: ex::join::factory::new(kit.clone(), conditions, fragments),
            scopes,
        },
        operators(kit.clone()),
        arguments,
        calls,
        kit.clone(),
    );
    let sessions_kit = kit.clone();
    let sessions = ryo_plan::typing_sessions::factory::new(kit.clone(), move || {
        statement_typing(sessions_kit.clone())
    });
    let cat_for_typing = catalog(kit.clone());
    let desc_for_typing = cat_for_typing.description();
    let terms_for_typing = cat_for_typing.terms();
    let typing = ryo_plan::factory::new(
        cat_for_typing,
        desc_for_typing,
        terms_for_typing,
        sessions,
        kit.clone(),
    );
    let expressions = plan_expressions::factory::new(kit.clone());
    let analysis = reachability::factory::new(kit.clone(), expressions.clone());
    let axes = axis_marks::factory::new(kit.clone(), expressions.clone(), analysis.clone());
    let selects = select_marks::factory::new(kit.clone(), analysis);
    let passes = ryo_plan::passes::factory::new(kit.clone(), expressions, axes, selects);
    let cols = || cut::columns::factory::new(kit.clone());
    let anchors = || cut::anchors::factory::new(cols(), kit.clone());
    let subtree = || cut::subtree::factory::new(cols(), kit.clone());
    let classify = cut::classify::factory::new(anchors(), cols(), subtree(), kit.clone());
    let locality = cut::locality::factory::new(anchors(), cols(), kit.clone(), subtree(), classify);
    let cut_filters = cut::pushdown::factory::new(
        ex::state::factory::new(kit.clone()),
        cols(),
        cut::origin::factory::new(cols(), kit.clone()),
        kit.clone(),
        locality,
    );
    let parts = LowerParts {
        merge,
        expand,
        kind_check: ryo_plan::kind_check::factory::new(
            catalog(kit.clone()),
            compare(kit.clone()),
            kit.clone(),
        ),
        typing,
        passes,
        partition: partition(kit.clone()),
    };
    let stages = LowerStages {
        cut_filters,
        reachability: split(),
        query_packs: low::judge::factory::new(kit.clone()),
        interner: low::step_intern::factory::new(kit.clone(), normalization),
        programs: logical_program::factory::new(kit.clone()),
    };
    ryo_plan::lower::factory::new(kit, parts, stages)
}

/// Builds a real `ryo_programs` loader for `load` adapter integration tests.
pub(crate) fn real_loader<I: Instruments>(kit: I) -> impl LoadServicePort {
    let words = dictionaries(kit.clone());
    let parser = catalog_parse::factory::new(parse(kit.clone()), kit.clone());
    let adm = admission::factory::new(catalog(kit.clone()), kit.clone());
    let asm = assembly::factory::new(
        lower(kit.clone()),
        logical_program::factory::new(kit.clone()),
        prepare(words.clone(), kit.clone()),
        terms(kit.clone()),
        words,
        adm,
        kit.clone(),
    );
    ryo_programs::factory::new(kit.clone(), move || {
        ryo_programs::load::factory::new(parser, asm, kit)
    })
    .loader()
}

/// Builds an empty [`LoadedRules`] backed by a valid frozen dictionary and reserved absent word.
#[must_use = "use the constructed empty LoadedRules in load tests"]
pub(crate) fn empty_loaded_rules() -> LoadedRules {
    let dictionary_service = dictionaries(Off);
    let mut dictionary = dictionary_service.layer(&FrozenDictionary::default());
    let _empty = dictionary_service.intern(&mut dictionary, TextBytes::from(&b""[..]));
    let absent = dictionary_service.reserve(&mut dictionary, TextBytes::from(&b""[..]));
    let frozen = dictionary_service.freeze(dictionary);
    LoadedRules {
        programs: Programs::from(ProgramParts {
            symbols: frozen,
            absent,
            catalogs: Vec::new(),
            rules: Vec::new(),
        }),
        refused: Vec::new(),
    }
}

/// Genuine in-memory fake implementing [`LoadOutboundPort`] with optional scripted responses.
#[derive(Clone, Debug, Default)]
pub(crate) struct LoadFake {
    /// Optional scripted per-group answers returned in FIFO order.
    scripted: Arc<Mutex<VecDeque<LoadedRules>>>,
    /// Number of groups seen across all `load` calls.
    groups_loaded: Arc<Mutex<usize>>,
}

impl LoadFake {
    /// Creates an in-memory fake answering one empty [`LoadedRules`] per requested group.
    #[must_use = "use LoadFake in unit tests"]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Creates a fake returning `answers` in FIFO order (falling back to empty rules if exhausted).
    #[must_use = "use scripted LoadFake in unit tests"]
    pub(crate) fn scripted(answers: Vec<LoadedRules>) -> Self {
        Self {
            scripted: Arc::new(Mutex::new(answers.into())),
            groups_loaded: Arc::new(Mutex::new(0_usize)),
        }
    }

    /// Returns the cumulative number of groups passed to `load`.
    #[must_use = "inspect the recorded group load count"]
    pub(crate) fn groups_loaded(&self) -> usize {
        *self
            .groups_loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl LoadOutboundPort for LoadFake {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let mut count = self
            .groups_loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *count += groups.groups.len();
        drop(count);

        let mut queue = self.scripted.lock().unwrap_or_else(PoisonError::into_inner);
        let mut out = Vec::with_capacity(groups.groups.len());
        for _group in groups.groups {
            let entry = queue.pop_front().unwrap_or_else(empty_loaded_rules);
            out.push(entry);
        }
        drop(queue);
        out
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

/// Use the same worker configuration for the graph and both codec directions.
pub(crate) fn plan_snapshots(
    kit: impl Instruments,
) -> impl SnapshotServicePort + Clone + Send + Sync {
    let steps = step_snapshot::factory::new(kit.clone());
    let patterns = prefix_pattern_snapshot::factory::new(kit.clone());
    let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, kit.clone());
    ops::snapshot::factory::new(steps, prefixes, kit)
}

/// Select a matched reader and writer for this test cache.
pub(crate) fn snapshots_for<I>(
    kit: I,
) -> impl ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone
where
    I: Instruments,
{
    let plans = plan_snapshots(kit.clone());
    let words = dictionaries(kit.clone());
    ryo_programs::factory::new(kit.clone(), move || {
        ryo_programs::program_snapshot::factory::new(plans, words, kit)
    })
    .snapshots()
}
