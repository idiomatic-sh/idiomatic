//! Program and input construction for executable worker examples.
use crate::tables::{Store, TestTable};
use instrumentation::{Instruments, Off};
use ops::compare::concepts::binding::interface::BindingServicePort;
use ops::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use ops::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use ops::kernel_prepare::interface::KernelPrepareServicePort;
use ops::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use ops::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use ops::kernels::concepts::execution_policies::interface::DispatchPolicies;
use ops::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use ops::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use ops::kernels::concepts::scan_bindings::interface::{ProbePolicies, TraversalPolicies};
use ops::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use ops::kernels::concepts::selection_access::interface::SelectionAccessServicePort;
use ops::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use ops::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use ops::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use ops::operator_catalog::collections::operators::base::types::BaseWriter;
use ops::operator_catalog::collections::operators::rows::types::RowsWriter;
use ops::operator_catalog::collections::operators::union::types::UnionWriter;
use ops::operator_catalog::concepts::capture_dictionary;
use ops::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryServicePort as CaptureDictionary;
use ops::operator_catalog::concepts::capture_walk;
use ops::operator_catalog::concepts::occurrence_sink;
use ops::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort as OccurrenceSink;
use ops::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use ops::operator_catalog::concepts::operator_selection::interface::OperatorSelectionServicePort;
use ops::operator_catalog::interface::OperatorCatalogServicePort;
use ops::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use ops::prepare::concepts::{demands, graph_binding, stop_meta, subgraph};
use ops::prepare::concepts::{
    prefix_anchors, prefix_compilation, prefix_expand, prefix_fields, prefix_joins,
    prefix_patterns, prefix_predicates, prefix_probes, prefix_semijoins,
};
use ops::prepare::concepts::{prefix_pattern_snapshot, prefix_snapshot, step_snapshot};
use ops::run::concepts::node_publication::interface::NodePublicationServicePort;
use ops::run::concepts::writers::interface::WritersServicePort;
use ops::run::concepts::{
    prefix_eval, prefix_match, prefix_materialize, prefix_pattern_eval, prefix_pattern_walk,
    prefix_union,
};
use ops::run::interface::RunServicePort;
use ops::scalar_bindings::interface::ScalarBindingsServicePort;
use ops::snapshot;
use ryo_operators as ops;
use ryo_operators::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::file_resources::types::OpenFileBytes;
use ryo_operators::file_run::{factory as file_run, interface::FileRunServicePort as _};
use ryo_operators::kernels::concepts::composite_probe::types::CompositeProbeReader;
use ryo_operators::kernels::interface::KernelsServicePort;
use ryo_operators::kernels::types::SelectionPolicies;
use ryo_operators::operator_catalog::collections::operators::project::types::ProjectWriter;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::BoundObservationPlace;
use ryo_operators::prepare::types::Demand;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::render_rows::interface::RenderRowsServicePort;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_operators::run::types::AdmittedSubjects;
use ryo_operators::run::types::FactRows;
use ryo_operators::run::types::HeldRows;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::NodeTable;
use ryo_operators::run::types::RunPhase;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::run::types::TraversalFieldWords;
use ryo_operators::scalar_selection;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker::interface::WorkerServicePort;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::terms::collections::vocabularies;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Bind the built-in vocabulary to the recorder selected by the test or replay.
pub(crate) fn operator_catalog(
    kit: impl Instruments,
) -> impl OperatorCatalogServicePort
+ OperatorSelectionServicePort<Items: OperatorBindingsServicePort + Clone + Send + Sync> {
    ops::operator_catalog::factory::new(operator_bindings::factory::new(kit.clone()), kit)
}

/// Use one matcher for ordered groups and paired readers in this worker.
pub(crate) fn paired_columns(
    kit: impl Instruments,
) -> impl PairedBindingServicePort + Clone + Send + Sync {
    let matcher = ops::operator_catalog::concepts::ordered_match_groups::factory::new(
        kit.clone(),
        ops::operator_catalog::concepts::ordered_match_keys::factory::new(kit.clone()),
    );
    ops::operator_catalog::concepts::paired_columns::factory::new(
        kit.clone(),
        matcher,
        ops::run::concepts::row_groups::factory::new(kit, ProjectWriter::default()),
        CompositeProbeReader::default(),
    )
}

/// Configure native unary operations before instrumenting a dispatch.
pub(crate) fn unary(
    kit: impl Instruments,
    words: impl InternServicePort,
) -> impl UnaryBindingServicePort + Clone + Send + Sync {
    unary_with(
        kit.clone(),
        words,
        capture_dictionary::factory::new(kit.clone(), capture_walk::factory::new(kit.clone())),
        occurrence_sink::factory::new(kit),
    )
}
/// Supply the two selected capture policies to the normal worker factory.
pub(crate) fn unary_with(
    kit: impl Instruments,
    words: impl InternServicePort,
    dictionary: impl CaptureDictionary + Clone + Send + Sync,
    occurrences: impl OccurrenceSink + Clone + Send + Sync,
) -> impl UnaryBindingServicePort + Clone + Send + Sync {
    ops::kernels::concepts::unary_binding::factory::new(
        kit.clone(),
        words,
        ops::run::concepts::row_groups::factory::new(kit.clone(), ProjectWriter::default()),
        ops::kernels::concepts::graph_index_binding::factory::new(
            kit.clone(),
            ops::kernels::concepts::graph_read_binding::factory::new(kit),
        ),
        dictionary,
        occurrences,
    )
}
/// Select each execution collaborator before binding the worker.
pub(crate) fn execution<I>(
    kit: I,
    words: impl InternServicePort,
) -> impl ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>
where
    I: Instruments,
{
    execution_with_unary(kit.clone(), unary(kit, words))
}
/// Retain every native scan choice outside the selected unary worker.
fn execution_with_unary<I>(
    kit: I,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
) -> impl ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>
where
    I: Instruments,
{
    execution_with_scans(
        kit.clone(),
        unary,
        ops::run::concepts::writers::factory::new(kit.clone()),
        paired_columns(kit.clone()),
        ops::kernels::concepts::axis::factory::new(kit.clone()),
        ops::kernels::concepts::selection_scan::factory::new(
            kit.clone(),
            ops::kernels::concepts::band::factory::new(kit.clone()),
            ops::kernels::concepts::band_paths::factory::new(kit.clone()),
            ops::operator_catalog::concepts::candidate_cursor::factory::new(kit.clone()),
            ops::kernels::concepts::flat_eval::factory::new(kit),
        ),
    )
}
/// Bind the same worker with caller-supplied scan and output policies.
pub(crate) fn execution_with_scans<I>(
    kit: I,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
    writers: impl WritersServicePort + Clone + Send + Sync,
    paired: impl PairedBindingServicePort + Clone + Send + Sync,
    axis: impl AxisBindingServicePort + Clone + Send + Sync,
    selection: impl SelectionBindingServicePort + Clone + Send + Sync,
) -> impl ExecutionPoliciesServicePort<Execution: ExecutionBindingServicePort<Kit = I>>
where
    I: Instruments,
{
    let tables = ops::run::concepts::native_tables::factory::new(kit.clone(), writers.clone());
    ops::kernels::concepts::execution_policies::factory::new(
        kit.clone(),
        ops::run::concepts::node_publication::factory::new(
            kit.clone(),
            ops::run::concepts::worker_recipe::factory::new(kit.clone(), writers.clone()),
        ),
        ops::run::concepts::inputs::factory::new(kit.clone(), tables.clone(), writers.clone()),
        ops::run::concepts::native_keyed::factory::new(kit.clone(), tables),
        DispatchPolicies {
            execution: ops::kernels::concepts::kernel_execution::factory::new(kit.clone()),
            restricted: ops::kernels::concepts::restricted::factory::new(kit.clone()),
            paths: ops::kernels::concepts::selection_paths::factory::new(kit.clone()),
            seeded: ops::kernels::concepts::seeded_projection::factory::new(kit.clone()),
            activation: ops::active_kernel::factory::new(kit.clone()),
            order: ops::kernels::concepts::select_order::factory::new(kit.clone()),
            standard: ops::kernels::concepts::execute::factory::new(
                kit.clone(),
                ops::kernels::concepts::traversal::factory::new(kit.clone()),
            ),
        },
        ops::kernels::concepts::scan_bindings::factory::new(
            kit.clone(),
            TraversalPolicies {
                ordered: ops::operator_catalog::concepts::ordered_dfs_kernel::factory::new(
                    kit.clone(),
                ),
                hierarchy: axis,
                worklist: worklist(kit.clone()),
            },
            unary,
            paired.clone(),
            ops::kernels::concepts::ordered_sets_binding::factory::new(
                kit.clone(),
                paired,
                writers.clone(),
                ops::operator_catalog::concepts::output_binding::factory::new(
                    kit.clone(),
                    BaseWriter::default(),
                    RowsWriter::default(),
                    UnionWriter::default(),
                ),
            ),
            selection,
            ProbePolicies {
                keyed: ops::kernels::concepts::keyed::factory::new(kit.clone()),
                partitions: ops::kernels::concepts::partition_binding::factory::new(
                    kit,
                    writers.clone(),
                ),
            },
        ),
        writers,
    )
}

/// Use the same recorder for compiled alternatives and interpreted patterns.
pub(crate) fn globs<I>(kit: &I) -> impl GlobMatchingServicePort + Clone + use<I>
where
    I: Instruments,
{
    let patterns = ops::compare::concepts::glob_pattern::factory::new(kit.clone());
    ops::compare::concepts::glob_matching::factory::new(kit.clone(), patterns)
}

/// Choose the native scalar evaluator for worker fixtures.
pub(crate) fn evaluation<I, Fns>(
    items: Fns,
    kit: &I,
) -> impl EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection = Fns>
+ GlobCompilerServicePort
+ Clone
+ use<I, Fns>
where
    I: Instruments,
    Fns: ScalarSelectionServicePort + Clone,
{
    let scalar = ops::compare::concepts::scalar_evaluation::factory::new(kit.clone(), items);
    ops::compare::concepts::evaluation_binding::factory::new(scalar, globs(kit), kit.clone())
}

/// Compose the native scalar vocabulary and evaluator with the fixture's observer.
pub(crate) fn native_evaluation<I>(
    kit: &I,
) -> impl EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection: ScalarSelectionServicePort + Clone + Send + Sync>
+ GlobCompilerServicePort
+ Clone
+ use<I>
where
    I: Instruments,
{
    evaluation(scalar_selection::factory::new(kit.clone()), kit)
}

/// Inject the same observer into scalar comparison and kernel execution.
pub(crate) fn kernels<I, Words>(
    dictionaries: Words,
    kit: I,
) -> impl KernelsServicePort<Store, Selection: ScalarSelectionServicePort + Clone + Send + Sync>
where
    I: Instruments,
    Words: InternServicePort,
{
    kernels_with_unary(dictionaries.clone(), kit.clone(), unary(kit, dictionaries))
}
/// Configure the complete worker around one selected unary binding.
pub(crate) fn kernels_with_unary(
    dictionaries: impl InternServicePort,
    kit: impl Instruments,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
) -> impl KernelsServicePort<Store, Selection: ScalarSelectionServicePort + Clone + Send + Sync> {
    configured_kernels(
        operator_bindings::factory::new(kit.clone()),
        ops::compare::concepts::binding::factory::new(kit.clone(), dictionaries),
        kit.clone(),
        ops::kernels::concepts::selection_access::factory::new(kit.clone()),
        ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
        execution_with_unary(kit, unary),
    )
}

/// Compose the native worker and the replay observer around the same policies.
pub(crate) fn configured_kernels<Ops>(
    items: Ops,
    binder: impl BindingServicePort,
    kit: impl Instruments,
    select: impl SelectionAccessServicePort,
    uniqueness: impl SelectUniquenessServicePort,
    policies: impl ExecutionPoliciesServicePort,
) -> impl KernelsServicePort<Store, Selection: ScalarSelectionServicePort + Clone + Send + Sync>
where
    Ops: OperatorBindingsServicePort + Clone + Send + Sync,
{
    ryo_operators::kernels::factory::new(
        kit.clone(),
        ryo_operators::kernels::concepts::recipe_binding::factory::new(
            &ops::operator_catalog::factory::new(items, kit.clone()),
            ryo_operators::compare::factory::new(native_evaluation(&kit), kit.clone()),
            binder,
            kit.clone(),
            SelectionPolicies {
                planner: ops::operator_catalog::concepts::select_execution::factory::new(kit),
                access: select,
            },
            uniqueness,
        ),
        policies,
    )
}
/// File-local resources lent to the evaluation worker.
pub(crate) struct Inputs<Tree, const COUNTED: bool = false, const DIRECT: bool = false> {
    /// Supplied tables indexed by relation or input ordinal.
    pub tables: Vec<TestTable>,
    /// Output tables published by earlier hosted nodes.
    pub hosted: Vec<TestTable>,
    /// Whether this worker has reached the end of the file stream.
    pub closed: bool,
    /// Identity of the current input file.
    pub file: CellWord,
    /// Request one refused fill from the relation provider.
    pub fail_next_fill: bool,
    /// Native tree for the current file.
    pub tree: Tree,
    /// Interned tree-syntax kind names.
    pub grammar_kinds: TestTable,
    /// Interned tree-syntax field names.
    pub grammar_fields: TestTable,
    /// Carriage policy for native text cells.
    pub text_policy: Vec<TextCarriage>,
    /// Whether a native relation has already been filled.
    pub extent: NativeExtent,
}
/// Replay the same physical input against the counted store without changing any rows or resources.
impl<Tree, const DIRECT: bool> From<Inputs<Tree>> for Inputs<Tree, true, DIRECT> {
    fn from(input: Inputs<Tree>) -> Self {
        let Inputs {
            tables,
            hosted,
            closed,
            file,
            fail_next_fill,
            tree,
            grammar_kinds,
            grammar_fields,
            text_policy,
            extent,
        } = input;
        Self {
            tables,
            hosted,
            closed,
            file,
            fail_next_fill,
            tree,
            grammar_kinds,
            grammar_fields,
            text_policy,
            extent,
        }
    }
}
/// Test providers supply prebuilt tables and need no mutable worker state.
pub(crate) struct FixtureFill<'a, T>(pub(crate) &'a mut T);

impl<'a, T, W> From<(&'a mut T, W, &'a mut Dictionary)> for FixtureFill<'a, T> {
    fn from((input, _, _): (&'a mut T, W, &'a mut Dictionary)) -> Self {
        Self(input)
    }
}

impl<Tree: TreeReadServicePort, const COUNTED: bool, const DIRECT: bool> RelationFillServicePort
    for FixtureFill<'_, Inputs<Tree, COUNTED, DIRECT>>
{
    fn fill(self, relation: RelationInput, _: &Demand) -> Result<(), OperatorFault> {
        if std::mem::take(&mut self.0.fail_next_fill) {
            return Err(OperatorFault::Fill(
                String::from("relation provider refused").into(),
            ));
        }
        usize::try_from(u32::from(relation))
            .ok()
            .and_then(|index| self.0.tables.get(index))
            .map(|_| ())
            .ok_or(OperatorFault::NotRun)
    }
}
impl<Tree: TreeReadServicePort, const COUNTED: bool, const DIRECT: bool>
    PlanInputsServicePort<Store<COUNTED, DIRECT>> for Inputs<Tree, COUNTED, DIRECT>
{
    type Fill<'fill, W>
        = FixtureFill<'fill, Self>
    where
        Self: 'fill,
        W: WorkerWriteServicePort<Store = Store<COUNTED, DIRECT>> + 'fill;

    type TreeReader = Tree::Lookup;
    fn facts(&self, relation: RelationInput) -> FactRows<TestTable> {
        match usize::try_from(u32::from(relation))
            .ok()
            .and_then(|index| self.tables.get(index))
        {
            Some(table) => FactRows::Lent(table.clone()),
            None => FactRows::Refused(OperatorFault::NotRun),
        }
    }
    fn frontier(&self, _: FrontierPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(0.into())
    }
    fn hosted(&self, number: HostedNumber) -> HeldRows<TestTable> {
        usize::try_from(u32::from(number))
            .ok()
            .and_then(|index| self.hosted.get(index))
            .cloned()
            .map_or(HeldRows::Withheld(0.into()), HeldRows::Held)
    }
    fn supplied(&self, number: InputNumber) -> HeldRows<TestTable> {
        self.tables
            .get(usize::from(number))
            .cloned()
            .map_or(HeldRows::Withheld(0.into()), HeldRows::Held)
    }
    fn observation(&self, _: BoundObservationPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(0.into())
    }
    fn tree_reader(&self) -> &Self::TreeReader {
        self.tree.lookup()
    }
    fn tree(&self) -> &FileColumns {
        self.tree.as_ref()
    }
    fn phase(&self) -> RunPhase<'_> {
        if self.closed {
            RunPhase::AfterLastFile(AdmittedSubjects(&[]))
        } else {
            RunPhase::File(self.file)
        }
    }
    fn kind_words(&self) -> &[CellWord] {
        self.grammar_kinds.vocabulary_words()
    }
    fn field_words(&self) -> TraversalFieldWords<'_> {
        TraversalFieldWords::File(self.grammar_fields.vocabulary_words())
    }
    fn native_extent(&self, _: RelationInput) -> NativeExtent {
        self.extent
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        &self.text_policy
    }
}
/// Source bytes and the dictionary used for rendering and interning.
pub(crate) struct Context<Words> {
    /// Worker word operations.
    pub dictionaries: Words,
    /// Captured renderer spellings by syntax context and requested node.
    pub rendered: BTreeMap<String, Vec<Option<String>>>,
    /// Per-worker interned text.
    pub dictionary: Dictionary,
    /// Contents of the open source file.
    pub bytes: Vec<u8>,
}
impl<Words: InternServicePort> RenderRowsServicePort for &mut Context<Words> {
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        requests.map(move |request| {
            let text = self
                .rendered
                .get(request.context.as_ref())
                .and_then(|words| words.get(usize::try_from(u32::from(request.node)).ok()?))
                .and_then(Option::as_ref);
            let outcome = text.map_or(RenderOutcome::NotApplicable, |word| {
                RenderOutcome::Rendered(
                    self.dictionaries
                        .intern(&mut self.dictionary, word.as_bytes().into()),
                )
            });
            Ok(outcome)
        })
    }
}
impl<Words: InternServicePort> FileResourcesServicePort for Context<Words> {
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.dictionaries.find(&self.dictionary, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.dictionaries.intern(&mut self.dictionary, text)
    }
    fn words(&self) -> &Dictionary {
        &self.dictionary
    }

    type Render<'a> = &'a mut Self;
    fn path(&self, _: CellWord) -> TextBytes<'_> {
        b"django/input.py".as_slice().into()
    }
    fn capture_path(&self, _: CellWord) -> Result<CapturePath, OperatorFault> {
        Ok(CapturePath::from(Arc::<Path>::from(Path::new(
            "django/input.py",
        ))))
    }
    fn absent_word(&self) -> TextId {
        u32::MAX.into()
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        self
    }
    fn source(&self) -> OpenFileBytes<'_> {
        self.bytes.as_slice().into()
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.dictionary
    }
}
/// Compile the caller's real operation and run it on its borrowed tables using an injected observer.
pub(crate) fn restore<Tree, I, Words, Inputs>(
    file_tree: Tree,
    dictionaries: Words,
    op: &OperatorCall,
    inputs: Inputs,
    shapes: &[Shape],
    tables: Vec<TestTable>,
    kit: I,
) -> Result<
    Work<Tree, Words, impl RunServicePort<Store> + use<Tree, I, Words, Inputs>>,
    OperatorFault,
>
where
    Inputs: IntoIterator<Item = PlanInput<'static>>,
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
{
    let sources = inputs.into_iter().collect::<Vec<_>>();
    restore_graph(
        file_tree,
        dictionaries,
        &[(op, sources.as_slice())],
        shapes,
        tables,
        kit,
    )
}
/// Prepare a genuine multi-node graph; call sites may hold or release intermediate results.
pub(crate) fn restore_graph<'plan, Tree, I, Words>(
    file_tree: Tree,
    dictionaries: Words,
    steps: &[(&'plan OperatorCall, &'plan [PlanInput<'plan>])],
    shapes: &[Shape],
    tables: Vec<TestTable>,
    kit: I,
) -> Result<Work<Tree, Words, impl RunServicePort<Store> + use<Tree, I, Words>>, OperatorFault>
where
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
{
    let base = dictionaries.layer(&FrozenDictionary::default());
    using_dictionary(file_tree, dictionaries, steps, shapes, tables, kit, base)
}
/// Prepare operations using the same dictionary that supplied the fixture's stored word IDs.
pub(crate) fn using_dictionary<'plan, Tree, I, Words>(
    file_tree: Tree,
    dictionaries: Words,
    steps: &[(&'plan OperatorCall, &'plan [PlanInput<'plan>])],
    shapes: &[Shape],
    tables: Vec<TestTable>,
    kit: I,
    dictionary: Dictionary,
) -> Result<Work<Tree, Words, impl RunServicePort<Store> + use<Tree, I, Words>>, OperatorFault>
where
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
{
    let scan = prefix(kit.clone(), &file_tree);
    using_dictionary_bound(
        (file_tree, scan),
        dictionaries,
        steps,
        shapes,
        tables,
        kit,
        dictionary,
    )
}
/// Restore a replay using its already selected syntax worker.
pub(crate) fn using_dictionary_bound<'plan, Tree, I, Words, Prefix>(
    file_tree: (Tree, Prefix),
    dictionaries: Words,
    steps: &[(&'plan OperatorCall, &'plan [PlanInput<'plan>])],
    shapes: &[Shape],
    tables: Vec<TestTable>,
    kit: I,
    dictionary: Dictionary,
) -> Result<
    Work<Tree, Words, impl RunServicePort<Store, Prefix = Prefix> + use<Tree, I, Words, Prefix>>,
    OperatorFault,
>
where
    Prefix: PrefixServicePort,
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
{
    let (file_tree, scan) = file_tree;
    let selected = native_evaluation(&kit);
    with_evaluation(
        (file_tree, dictionaries, scan),
        steps,
        shapes,
        tables,
        kit,
        dictionary,
        selected,
    )
}
/// Install one evaluator in the row scanner and file stop policy.
pub(crate) fn with_evaluation<'plan, Tree, I, E, Words, Prefix>(
    (file_tree, dictionaries, prefix): (Tree, Words, Prefix),
    steps: &[(&'plan OperatorCall, &'plan [PlanInput<'plan>])],
    shapes: &[Shape],
    tables: Vec<TestTable>,
    kit: I,
    dictionary: Dictionary,
    evaluation: E,
) -> Result<
    Work<Tree, Words, impl RunServicePort<Store, Prefix = Prefix> + use<Tree, I, Words, Prefix, E>>,
    OperatorFault,
>
where
    Tree: TreeReadServicePort,
    I: Instruments,
    E: EvaluationBindingServicePort
        + ScalarBindingsServicePort
        + GlobCompilerServicePort
        + Clone
        + Send
        + Sync,
    E::Selection: ScalarSelectionServicePort + Clone + Send + Sync,
    Prefix: PrefixServicePort,
    Words: InternServicePort,
{
    let compare = ops::compare::factory::new(evaluation.clone(), kit.clone());
    let kernels = ryo_operators::kernels::factory::new(
        kit.clone(),
        ryo_operators::kernels::concepts::recipe_binding::factory::new(
            &operator_catalog(kit.clone()),
            compare,
            ryo_operators::compare::concepts::binding::factory::new(
                kit.clone(),
                dictionaries.clone(),
            ),
            kit.clone(),
            SelectionPolicies {
                planner: ops::operator_catalog::concepts::select_execution::factory::new(
                    kit.clone(),
                ),
                access: ops::kernels::concepts::selection_access::factory::new(kit.clone()),
            },
            ops::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
        ),
        execution(kit.clone(), dictionaries.clone()),
    );
    let driver = ops::run::factory::new(
        ops::run_driver::factory::new(
            kernels.clone(),
            ryo_operators::stops::factory::new(
                ryo_operators::stops::concepts::decision::factory::new(
                    evaluation,
                    ryo_operators::stops::concepts::sets::factory::new(kit.clone()),
                    kit.clone(),
                ),
                prefix,
                &kit,
            ),
            evaluator(kit.clone()),
            ops::fact_selection::factory::new(kit.clone()),
            kit.clone(),
        ),
        ops::frame_owner::factory::new(Store::<false>::default(), kit.clone()),
    );
    with_driver(
        (
            file_tree,
            dictionaries,
            driver,
            ryo_operators::prepare::concepts::logical_program::factory::new(kit.clone()),
        ),
        steps,
        shapes,
        tables,
        kit,
        dictionary,
        kernels,
    )
}

/// Bind the request with the supplied kernels and reuse the caller's configured driver.
pub(crate) fn with_driver<'plan, Tree, I, Words, D>(
    (file_tree, dictionaries, driver, builder): (Tree, Words, D, impl LogicalProgramServicePort),
    steps: &[(&'plan OperatorCall, &'plan [PlanInput<'plan>])],
    shapes: &[Shape],
    tables: Vec<TestTable>,
    kit: I,
    dictionary: Dictionary,
    kernels: impl KernelPrepareServicePort,
) -> Result<Work<Tree, Words, D>, OperatorFault>
where
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
    D: RunServicePort<Store>,
{
    let mut logical = LogicalProgram::default();
    for (index, shape) in shapes.iter().enumerate() {
        builder.input(
            &mut logical,
            PlanInput::Supplied(index.into()),
            shape.clone(),
        );
        builder.input(
            &mut logical,
            PlanInput::Relation(
                u32::try_from(index)
                    .map_err(|_too_large| OperatorFault::MissingInput)?
                    .into(),
            ),
            shape.clone(),
        );
    }
    for (_, inputs) in steps {
        for &source in *inputs {
            let number = match source {
                PlanInput::Tree(tree) => tree.relation,
                PlanInput::Hosted(number) => u32::from(number).into(),
                PlanInput::Observation(place) => u32::from(place.input).into(),
                PlanInput::Catalog { input, .. } => input,
                PlanInput::Frontier(place) => u32::try_from(usize::from(place.input))
                    .map_err(|_too_large| OperatorFault::MissingInput)?
                    .into(),
                PlanInput::Supplied(_) | PlanInput::Node(_) | PlanInput::Relation(_) => continue,
            };
            if let Some(shape) = shapes.get(
                usize::try_from(u32::from(number))
                    .map_err(|_too_large| OperatorFault::MissingInput)?,
            ) {
                builder.input(&mut logical, source, shape.clone());
            }
        }
    }
    let nodes = steps.iter().map(|&(call, inputs)| {
        builder.node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        )
    });
    let node = nodes.last().ok_or(OperatorFault::MissingInput)?;
    let mut context = Context {
        dictionaries: dictionaries.clone(),
        rendered: BTreeMap::new(),
        dictionary,
        bytes: b"fixture text".to_vec(),
    };
    let plan = planner(
        kernels,
        dictionaries.clone(),
        relation_catalog(kit.clone()),
        prefix_compiler(dictionaries, kit.clone()),
        kit,
    )
    .prepare(&logical, &[], context.symbols())?;
    Ok(Work {
        worker: driver,
        plan,
        input: Inputs {
            tables,
            hosted: Vec::new(),
            closed: false,
            file: 0.into(),
            fail_next_fill: false,
            tree: file_tree,
            grammar_kinds: TestTable::vocabulary([]),
            grammar_fields: TestTable::vocabulary([]),
            text_policy: Vec::new(),
            extent: NativeExtent::Filled,
        },
        context,
        node,
    })
}
/// Prepared graph, physical worker and file inputs for a single invocation.
pub(crate) struct Work<Tree, Words, D> {
    /// Worker with its bound table store, execution policy and retained frame.
    pub worker: D,
    /// Compiled logical program.
    pub plan: PreparedProgram,
    /// Physical sources visible to this invocation.
    pub input: Inputs<Tree>,
    /// Render and dictionary resources for this file.
    pub context: Context<Words>,
    /// Final requested output node.
    pub node: PlanNodeId,
}
/// Evaluate the last node and read its recorded table.
pub(crate) fn execute<Tree, Words, D>(
    work: &mut Work<Tree, Words, D>,
) -> Result<NodeTable<TestTable>, OperatorFault>
where
    Tree: TreeReadServicePort,
    D: RunServicePort<Store>,
    Words: InternServicePort,
{
    at(work, work.node)
}
/// Evaluate the requested node in the existing worker.
pub(crate) fn at<Tree, Words, D>(
    work: &mut Work<Tree, Words, D>,
    node: PlanNodeId,
) -> Result<NodeTable<TestTable>, OperatorFault>
where
    Tree: TreeReadServicePort,
    D: RunServicePort<Store>,
    Words: InternServicePort,
{
    file_run::new(&mut work.worker, &mut work.input, &mut work.context).run(&work.plan, node)?;
    Ok(work.worker.table(node))
}

/// Select the same unmeasured file storage for every operator fixture.
pub(crate) fn empty_tree() -> impl TreeReadServicePort {
    let lookup = ryo_table::factory::new(Off, IndexSpare::default()).row_lookup();
    ryo_tree::factory::new(Off, lookup).empty()
}

/// Bind the recorder and the lookup belonging to this fixture's file.
pub(crate) fn prefix<I, Tree>(kit: I, tree: &Tree) -> impl PrefixServicePort + use<I, Tree>
where
    I: Instruments,
    Tree: TreeReadServicePort,
{
    worker(kit, tree.lookup().clone()).prefix()
}

/// Assemble the real readers selected for the worker fixtures and operator replays.
pub(crate) fn relation_catalog(
    instruments: impl Instruments,
) -> impl CatalogServicePort + Send + Sync {
    let writer = ryo_relations::row_writer::factory::new(instruments.clone());
    let description = ryo_relations::description::factory::new(instruments.clone());
    let terms = ryo_relations::terms::factory::new(
        instruments.clone(),
        vocabularies::declaration_kind::factory::new(instruments.clone()),
        vocabularies::parameter_kind::factory::new(instruments.clone()),
        vocabularies::value_kind::factory::new(instruments.clone()),
        vocabularies::mapping_kind::factory::new(instruments.clone()),
        vocabularies::dependency_kind::factory::new(instruments.clone()),
        vocabularies::dependency_origin::factory::new(instruments.clone()),
    );
    let cells = ryo_relations::cells::factory::new(instruments.clone());
    let form =
        ryo_relations::form::factory::new(cells.clone(), writer.clone(), instruments.clone());
    ryo_relations::factory::new(description, terms, cells, writer, form, instruments)
}

/// Choose the snapshot and scan policies at the executable test and replay boundary.
pub(crate) fn worker<I, L>(recorder: I, lookup: L) -> impl WorkerServicePort
where
    I: Instruments,
    L: TreeLookupServicePort,
{
    let codec = move |instruments: I| {
        let steps = step_snapshot::factory::new(instruments.clone());
        let patterns = prefix_pattern_snapshot::factory::new(instruments.clone());
        let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, instruments.clone());
        snapshot::factory::new(steps, prefixes, instruments)
    };

    let prefix = move |kit: I| {
        let writers = ops::run::concepts::writers::factory::new(kit.clone());
        let pass = prefix_match::factory::new(kit.clone(), lookup);
        let walk = prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
        let patterns = prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
        let tables = prefix_materialize::factory::new(
            kit.clone(),
            pass.clone(),
            patterns.clone(),
            ops::run::concepts::row_groups::factory::new(kit.clone(), ProjectWriter::default()),
            writers.clone(),
        );
        let unions =
            prefix_union::factory::new(kit.clone(), patterns.clone(), tables.clone(), writers);
        let scan = prefix_eval::factory::new(kit.clone(), pass, patterns.clone(), unions.clone());
        ops::prefix::factory::new(kit, scan, patterns, tables, unions)
    };
    ops::factory::new(recorder, codec, prefix)
}

/// Select each prefix stage explicitly for the test worker.
pub(crate) fn prefix_compiler<I, W>(words: W, kit: I) -> impl PrefixCompilationServicePort + Sync
where
    I: Instruments,
    W: InternServicePort,
{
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

/// Assemble preparation for tests and replay using the same worker instruments in every stage.
pub(crate) fn planner(
    kernels: impl KernelPrepareServicePort,
    dictionaries: impl InternServicePort,
    catalog: impl CatalogServicePort + Sync,
    prefixes: impl PrefixCompilationServicePort + Sync,
    kit: impl Instruments,
) -> impl PrepareServicePort {
    ops::prepare::factory::new(
        graph_binding::factory::new(
            kernels,
            demands::factory::new(dictionaries, kit.clone()),
            catalog,
            kit.clone(),
        ),
        stop_meta::factory::new(kit.clone()),
        subgraph::factory::new(kit.clone()),
        prefixes,
        kit,
    )
}

/// Keep recipe lookups and frame publications on the observer selected by this fixture.
pub(crate) fn evaluator(
    kit: impl Instruments,
) -> impl NodePublicationServicePort + Clone + Send + Sync {
    ops::run::concepts::node_publication::factory::new(
        kit.clone(),
        ops::run::concepts::worker_recipe::factory::new(
            kit.clone(),
            ops::run::concepts::writers::factory::new(kit),
        ),
    )
}

/// Choose each worklist policy before the scan opens its first table.
pub(crate) fn worklist(kit: impl Instruments) -> impl WorklistKernelServicePort {
    ops::kernels::concepts::worklist_kernel::factory::new(
        kit.clone(),
        ops::operator_catalog::concepts::worklist_columns::factory::new(kit.clone()),
        ops::operator_catalog::concepts::worklist_lattice::factory::new(kit.clone()),
        ops::operator_catalog::concepts::worklist_traversal::factory::new(kit),
    )
}
