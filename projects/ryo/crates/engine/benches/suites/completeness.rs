//! Classify the captured cross-file emit step by its operator identity.
use crate::fake_store::{self, Store, TestTable};
use crate::{corpus, graph, programs, screening, worker};
use instrumentation::Off;
use ryo_engine::completeness::interface::{CompletenessServicePort, RestrictionServicePort};
use ryo_engine::completeness::types::NamedPartial;
use ryo_engine::scan::errors::PartialCause;
use ryo_engine::scan::types::{PartialRead, PartialRelation};
use ryo_operators::completeness::interface::CompletenessServicePort as OperatorCompleteness;
use ryo_operators::completeness::types::AbsenceSensitivity;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_resources::types::{CapturePath, OpenFileBytes};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::types::{
    BoundObservationPlace, Demand, FrontierPlace, HostedNumber, InputNumber, PreparedProgram,
    RuleOrdinal,
};
use ryo_operators::relation_fill::interface::RelationFillServicePort;
use ryo_operators::render_rows::interface::RenderRowsServicePort as RenderRows;
use ryo_operators::render_rows::types::{RenderOutcome, RenderRequest};
use ryo_operators::run::types::{
    AdmittedSubjects, FactRows, HeldRows, NativeExtent, RunPhase, TextCarriage,
    TraversalFieldWords as FieldWords,
};
use ryo_operators::steps::types::{PlanNodeId, RelationInput};
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, WorkerRule};
use ryo_programs::bind::interface::BindServicePort as _;
use ryo_programs::bind::types::{BindLanguage, BindRequest};
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::table::types::{CellWord, Count};
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort as _;

/// Verifies `CompletenessServicePort::collect_rule_partials` preserves layout partials and filters
/// declared named partials using an unmeasured policy instance.
fn verify_rule_partial_collection(word: &str) -> Result<(), ReplayError> {
    let programs = programs::build_engine_programs(word);
    let dict_svc = worker::dictionaries(Off);
    let mut words = dict_svc.seeded(ProgramSymbolsView::from(&programs).0);
    let linked = screening::bench_linked_language();
    let workers = [WorkerRule {
        rule: RuleOrdinal::from(0_u32),
        given: Vec::new(),
        binding: BindingNumber(Count::from(0_usize)),
        slice: BindingSlice::Ordinary,
    }];
    let bound = screening::build_binder(dict_svc.clone(), dict_svc).bind(
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&linked),
            bindings: &workers,
            kind_words: &[],
        },
        &mut words,
    );
    let layout_partial = PartialRead {
        relation: PartialRelation::Named(RelationName::from("layout".to_owned())),
        cause: PartialCause::from("layout partial".to_owned()),
        lacking: Missing::Any,
    };
    let unmatched_named = NamedPartial {
        relation: &RelationName::from("unrelated_named".to_owned()),
        partial: &PartialRead {
            relation: PartialRelation::Named(RelationName::from("unrelated_named".to_owned())),
            cause: PartialCause::from("unrelated".to_owned()),
            lacking: Missing::Any,
        },
    };
    let policy = ryo_engine::completeness::factory::new(Off);
    let collected = CompletenessServicePort::collect_rule_partials(
        &policy,
        &bound,
        BindingNumber(Count::from(0_usize)),
        std::slice::from_ref(&layout_partial),
        std::iter::once(unmatched_named),
    );
    if collected.0 != [layout_partial] {
        return Err(ReplayError::new(
            "rule partial collection did not filter undeclared named partials",
        ));
    }
    Ok(())
}

/// Empty relation fill double returning `MissingInput`.
struct BenchMissingFill;
impl<'a, T, W> From<(&'a mut BenchDummyInputs<T>, W, &'a mut Dictionary)> for BenchMissingFill {
    fn from(_: (&'a mut BenchDummyInputs<T>, W, &'a mut Dictionary)) -> Self {
        Self
    }
}
impl RelationFillServicePort for BenchMissingFill {
    fn fill(self, _relation: RelationInput, _demand: &Demand) -> Result<(), OperatorFault> {
        Err(OperatorFault::MissingInput)
    }
}

/// Minimal [`PlanInputs`] double wrapping a read-only syntax tree.
struct BenchDummyInputs<T> {
    /// Syntax tree column backing tree reads.
    tree: T,
}

impl<T> PlanInputs<Store> for BenchDummyInputs<T>
where
    T: TreeReadServicePort,
{
    type TreeReader = T::Lookup;
    fn facts(&self, _relation: RelationInput) -> FactRows<TestTable> {
        FactRows::Refused(OperatorFault::MissingInput)
    }
    type Fill<'a, W>
        = BenchMissingFill
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = Store> + 'a;
    fn frontier(&self, _place: FrontierPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn hosted(&self, _number: HostedNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn supplied(&self, _number: InputNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn observation(&self, _place: BoundObservationPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(0_u32.into())
    }
    fn tree_reader(&self) -> &Self::TreeReader {
        self.tree.lookup()
    }
    fn tree(&self) -> &FileColumns {
        self.tree.as_ref()
    }
    fn phase(&self) -> RunPhase<'_> {
        RunPhase::AfterLastFile(AdmittedSubjects(&[]))
    }
    fn kind_words(&self) -> &[CellWord] {
        &[]
    }
    fn field_words(&self) -> FieldWords<'_> {
        FieldWords::Fixed(&[])
    }
    fn native_extent(&self, _relation: RelationInput) -> NativeExtent {
        NativeExtent::Filled
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        &[]
    }
}

/// No-op row renderer double for completeness restriction checks.
struct BenchDummyRender;
impl RenderRows for BenchDummyRender {
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
    ) -> impl Iterator<Item = Result<RenderOutcome, OperatorFault>> {
        requests.map(|_| Ok(RenderOutcome::NotApplicable))
    }
}

/// Minimal [`Resources`] double backed by an in-memory dictionary.
struct BenchDummyResources<D> {
    /// Interning service owning `dict`.
    dictionaries: D,
    /// Worker dictionary holding `absent`.
    dict: Dictionary,
    /// Reserved absent word identifier.
    absent: TextId,
}

impl<D> Resources for BenchDummyResources<D>
where
    D: InternServicePort<Instruments = Off>,
{
    type Render<'a> = BenchDummyRender;
    fn path(&self, _file: CellWord) -> TextBytes<'_> {
        TextBytes::from(&b""[..])
    }
    fn capture_path(&self, _file: CellWord) -> Result<CapturePath, OperatorFault> {
        Err(OperatorFault::UnboundCaptureFile)
    }
    fn absent_word(&self) -> TextId {
        self.absent
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        BenchDummyRender
    }
    fn source(&self) -> OpenFileBytes<'_> {
        OpenFileBytes::from(&b""[..])
    }
    fn words(&self) -> &Dictionary {
        &self.dict
    }
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.dictionaries.find(&self.dict, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.dictionaries.intern(&mut self.dict, text)
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.dict
    }
}

/// Runs `RestrictionServicePort::restrict_uncertain` over an empty node plan.
fn check_restriction<P>(policy: &P) -> Result<(), ReplayError>
where
    P: CompletenessServicePort,
{
    let stores = Store::default();
    let mut runner = worker::runner(stores.worker(WorkerShare(Count::from(1))), Off);
    let operators = graph::operators(Off);
    let trees = fake_store::trees(Off);
    let dictionaries = worker::dictionaries(Off);
    let mut dict = dictionaries.layer(&FrozenDictionary::default());
    let absent = dictionaries.reserve(&mut dict, TextBytes::from(&b""[..]));
    let mut inputs = BenchDummyInputs {
        tree: trees.empty(),
    };
    let mut resources = BenchDummyResources {
        dictionaries,
        dict,
        absent,
    };
    let mut restriction = P::Restriction::<'_, Store, _, _, _, _>::from((
        policy,
        &mut runner,
        &operators,
        &mut inputs,
        &mut resources,
    ));
    RestrictionServicePort::restrict_uncertain(
        &mut restriction,
        &PreparedProgram::default(),
        PlanNodeId::from(0_u32),
        &[],
    )
    .map_err(|err| ReplayError::new(format!("restrict_uncertain contract failed: {err:?}")))
}

/// Verifies `RestrictionServicePort::restrict_uncertain` succeeds on a clean empty program node.
fn verify_restriction_contract() -> Result<(), ReplayError> {
    check_restriction(&ryo_engine::completeness::factory::new(Off))
}

/// Measure just the classification of the captured positive join.
pub(crate) struct CompletenessReplay;

impl CompletenessReplay {
    /// Bind the worker catalog and record only classification at the selected point.
    pub(crate) fn bind(
        kit: &RecordingKit,
    ) -> (
        impl OperatorCompleteness + use<>,
        impl OperatorCatalog + use<>,
    ) {
        let instruments = kit.at_point("engine.completeness.sensitivity_of");
        let policy = ryo_engine::completeness::factory::new(instruments);
        let operators = graph::operators(kit.clone());
        (policy, operators)
    }
}

impl<P, O> ReplayCase<RecordingKit, (P, O)> for CompletenessReplay
where
    P: OperatorCompleteness + 'static,
    O: OperatorCatalog + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.completeness.sensitivity_of");
    type Prepared = (P, OperatorName);
    type Expected = bool;
    type Output<'a>
        = AbsenceSensitivity
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (policy, operators): (P, O),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        corpus::check_ops(
            capture,
            <Self as ReplayCase<RecordingKit, (P, O)>>::OPERATION,
            1,
        )?;
        let fixture = corpus::decode_capture(capture)?;
        let programs = programs::build_engine_programs(&fixture.present_word);
        let name = super::cross_file::closed_emit(&programs, &operators)?;
        verify_rule_partial_collection(&fixture.present_word)?;
        verify_restriction_contract()?;
        // The captured rule joins positive evidence only, so missing inputs cannot remove answers.
        Ok(Preparation {
            prepared: (policy, name),
            expected: true,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.sensitivity_of(state.1)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "completeness-positive-join",
            ((*expected) == (actual == AbsenceSensitivity::Monotonic))
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "expected monotonic={expected}, observed {actual:?}"
                    ))
                }),
        );
    }
}
