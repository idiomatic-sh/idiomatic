//! Minimal contract fixture exercising `LoadServicePort` and `BindService` measuring points.
use crate::composition::BindParts;
use crate::composition::LoadParts;
use crate::composition::SnapshotParts;
use crate::recorder::Recorder;
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::{OperatorCall, RowsArguments, SharedRows};
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::EmitSubject;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::ContextObservation;
use ryo_plan::lower::types::JudgedQuery;
use ryo_plan::lower::types::LowerRequest;
use ryo_plan::lower::types::ObservationProducer;
use ryo_plan::lower::types::Plan;
use ryo_plan::lower::types::PlannedRule;
use ryo_plan::lower::types::UnplannedRule;
use ryo_plan::lower::types::WorkerRule;
use ryo_plan::lower::types::{LogicalInputs, PreparedLogical};
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::BindLanguage;
use ryo_programs::bind::types::BindRequest;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::LoadRequest;
use ryo_programs::load::types::LoadedRules;
use ryo_programs::load::types::PackSource;
use ryo_programs::load::types::ProgramParts;
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_programs::load::types::Programs;
use ryo_programs::load::types::RuleSource;
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::terms::interface::TermsServicePort;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_table::table::types::ColumnName;
use std::sync::{LazyLock, Mutex};

use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::ObservationName;
use ryo_ryoql::query_tokens::types::QueryText;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use std::collections::HashMap;

/// Minimal lowering double returning one planned rule (`ord0`) and one unplanned rule (`ord1`).
struct ContractLower<L> {
    /// Project the prepared nodes using the production graph policies.
    delegate: L,
    /// Lowered plan returned by `LowerServicePort::lower`.
    plan: Mutex<Option<Plan>>,
    /// One prepared graph for the single accepted rule.
    graph: Mutex<Option<PreparedLogical<'static>>>,
}

impl<L: LowerServicePort> LowerServicePort for ContractLower<L> {
    fn lower(&self, _request: LowerRequest<'_>) -> Plan {
        self.plan
            .lock()
            .expect("plan lock")
            .take()
            .expect("single load")
    }

    fn logical<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p> {
        assert_eq!(plan.rules.len(), 1);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].binding, BindingNumber(Count::from(0_usize)));
        assert_eq!(rules[0].rule, plan.rules[0].rule);
        self.graph
            .lock()
            .expect("graph lock")
            .take()
            .expect("single merge")
    }
    fn program<'a>(&self, inputs: &'a LogicalInputs<'a>) -> LogicalProgram<'a> {
        self.delegate.program(inputs)
    }
    fn judge(
        &self,
        _query: &CheckedQuery,
        _kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        Err(PlanError::MissingEmit)
    }
}

/// Script the single accepted rule's real prepared operator outside program measurements.
struct ContractPrepare(Mutex<Option<PreparedProgram>>);

impl Prepare for ContractPrepare {
    fn prepare(
        &self,
        _program: &LogicalProgram<'_>,
        _kind_words: &[CellWord],
        _symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        Ok(self
            .0
            .lock()
            .expect("prepared lock")
            .take()
            .expect("single prepare"))
    }
}

/// Build the two-rule mixed plan (`ord0` planned, `ord1` unplanned) for the contract run.
fn contract_plan(ord0: RuleOrdinal, ord1: RuleOrdinal) -> Plan {
    let mut indices = HashMap::new();
    let _p0 = indices.insert(ord0, Count::from(0_usize));
    Plan {
        relations: Vec::new(),
        rules: vec![PlannedRule {
            rule: ord0,
            steps: vec![OperatorCall::Rows(SharedRows::from(RowsArguments {
                rows: Vec::new(),
                columns: vec![ColumnName::from("file".to_owned())],
            }))],
            emit: RuleEmit::Written(PlanEmit {
                step: StepNumber::from(0_usize),
                subject: EmitSubject::from("file".to_owned()),
                key: Vec::new(),
                subject_column: ColumnNumber::from(0_u32),
            }),
            cut: RuleCut::FileLocal,
            slice: RuleSlice::Unsliced,
            scopes: vec![StepScope::PerFile],
        }],
        unplanned: vec![UnplannedRule {
            rule: ord1,
            reason: PlanError::MissingEmit,
        }],
        indices,
    }
}

/// Build the parser before the measured load.
fn parser() -> impl ParseServicePort {
    ryo_ryoql::factory::new(crate::graph::reader(Off), Off)
}
/// The same two ordinals drive loading and binding.
fn ordinals() -> [RuleOrdinal; 2] {
    [0_u32, 1_u32].map(RuleOrdinal::from)
}
/// Select the production loader after the fixtures have been assembled.
pub(crate) fn loader<I>(kit: I) -> impl LoadServicePort
where
    I: Instruments,
{
    crate::composition::load(loader_parts(kit)).loader()
}
/// Provide selected collaborators separately to isolate assembly.
pub(crate) fn loader_parts<I>(
    kit: I,
) -> LoadParts<
    impl ParseServicePort,
    impl LowerServicePort,
    impl Prepare + Send,
    impl TermsServicePort + Send + Sync,
    impl CatalogServicePort + Send + Sync,
    impl InternServicePort<Instruments = I>,
    I,
>
where
    I: Instruments,
{
    let (lower, prepare) = scripted_graph();
    LoadParts {
        parse: parser(),
        lower,
        prepare,
        terms: crate::graph::terms(Off),
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(kit.clone()),
        instruments: kit,
    }
}
/// Install the selected lowerer and preparation policy.
pub(crate) fn binder(kit: impl Instruments) -> impl BindServicePort {
    let (lower, prepare) = scripted_graph();
    crate::composition::bind(BindParts {
        lower,
        prepare,
        catalog: crate::graph::relations(Off),
        dictionaries: crate::composition::symbols(kit.clone()),
        instruments: kit,
    })
    .binder()
}
/// Submit one planned rule and one authored refusal.
pub(crate) fn load(service: &impl LoadServicePort) -> LoadedRules {
    let [ord0, ord1] = ordinals();
    let catalog = QueryModuleCatalog::try_from(Vec::new())
        .unwrap_or_else(|err| panic!("empty catalog: {err}"));
    let id0 = RuleId::try_from(WrittenText::from("r0".to_owned()))
        .unwrap_or_else(|err| panic!("valid rule id: {err}"));
    let id1 = RuleId::try_from(WrittenText::from("r1".to_owned()))
        .unwrap_or_else(|err| panic!("valid rule id: {err}"));
    let text = rule_text();
    let observes = [ContextObservation {
        name: ObservationName::from("obs".to_owned()),
        columns: Vec::new(),
        producers: vec![ObservationProducer {
            rule: ord0,
            output: ObservationName::from("out".to_owned()),
        }],
    }];
    let sources = [
        RuleSource {
            rule: &id0,
            role: RuleRole::Emits,
            text: &text,
            parameters: &[],
            observes: &[],
            ordinal: ord0,
            tables: &[],
        },
        RuleSource {
            rule: &id1,
            role: RuleRole::Emits,
            text: &text,
            parameters: &[],
            observes: &observes,
            ordinal: ord1,
            tables: &[],
        },
    ];
    let packs = [PackSource {
        modules: &catalog,
        rules: &sources,
    }];
    service.load(LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &[],
    })
}
/// Bind both rules to the same worker.
pub(crate) fn bind(binder: &impl BindServicePort, programs: &Programs) -> BoundPrograms {
    prepare_bind(binder, programs)()
}

/// Seed the worker dictionary before measuring ordinary bindings.
pub(crate) fn prepare_bind<'a>(
    binder: &'a impl BindServicePort,
    programs: &'a Programs,
) -> impl FnOnce() -> BoundPrograms + 'a {
    let [ord0, ord1] = ordinals();
    let bind_rules = [
        WorkerRule {
            rule: ord0,
            given: Vec::new(),
            binding: BindingNumber(Count::from(0_usize)),
            slice: BindingSlice::Ordinary,
        },
        WorkerRule {
            rule: ord1,
            given: Vec::new(),
            binding: BindingNumber(Count::from(1_usize)),
            slice: BindingSlice::Ordinary,
        },
    ];
    let mut dict = crate::composition::symbols(Off).seeded(ProgramSymbolsView::from(programs).0);
    move || {
        binder.bind(
            programs,
            BindRequest {
                language: BindLanguage::Unclaimed,
                bindings: &bind_rules,
                kind_words: &[],
            },
            &mut dict,
        )
    }
}

/// Exercise both services through the same observer.
pub(crate) fn run_contract_session(recorder: &Recorder) {
    let loaded = load(&loader(recorder.clone()));
    let _bound = bind(&binder(recorder.clone()), &loaded.programs);
}
/// Assemble the real snapshot graph before measuring encoding.
pub(crate) fn codec() -> impl ProgramSnapshotServicePort {
    let plan_codec = crate::composition::codec(Off);
    crate::composition::snapshot(SnapshotParts {
        plan_codec,
        dictionaries: crate::composition::symbols(Off),
        instruments: Off,
    })
    .snapshots()
}
/// A non-empty dictionary with a distinct reserved spelling.
pub(crate) fn seeded() -> Programs {
    let dictionaries = crate::composition::symbols(Off);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    let _first = dictionaries.intern(&mut words, b"first".as_slice().into());
    let absent = dictionaries.reserve(&mut words, b"".as_slice().into());
    Programs::from(ProgramParts {
        symbols: dictionaries.freeze(words),
        absent,
        catalogs: Vec::new(),
        rules: Vec::new(),
    })
}

/// Initialize lazy platform locks along with the scripted answers, before profiling.
fn scripted_answer<T>(answer: T) -> Mutex<Option<T>> {
    let slot = Mutex::new(None);
    *slot.lock().expect("fresh answer slot") = Some(answer);
    slot
}

/// Construct the scripted collaborator's answers before measuring the programs service.
/// The reusable template supplies stable borrows for the plan's single literal operator.
fn scripted_graph() -> (impl LowerServicePort, ContractPrepare) {
    static TEMPLATE: LazyLock<Plan> = LazyLock::new(|| {
        let [ord0, ord1] = ordinals();
        contract_plan(ord0, ord1)
    });
    let delegate = crate::graph::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        crate::graph::passes(Off),
        crate::graph::partition(Off),
    );
    let worker = WorkerRule {
        rule: ordinals()[0],
        given: Vec::new(),
        binding: BindingNumber(Count::from(0_usize)),
        slice: BindingSlice::Ordinary,
    };
    let graph = delegate.logical(&TEMPLATE, &[worker]);

    let prepared = {
        let dictionaries = crate::composition::symbols(Off);
        let service = crate::prepare::preparation(dictionaries.clone(), Off);
        let mut words = dictionaries.layer(&FrozenDictionary::default());
        let lists = LogicalInputs::from(&graph);
        let logical = delegate.program(&lists);
        service
            .prepare(&logical, &[], &mut words)
            .expect("prepare literal source")
    };
    (
        ContractLower {
            plan: scripted_answer(TEMPLATE.clone()),
            graph: scripted_answer(graph),
            delegate,
        },
        ContractPrepare(scripted_answer(prepared)),
    )
}

/// Query text shared by both ordinal positions of the load request.
fn rule_text() -> RuleText {
    RuleText::Written(QueryText::from(
        "let hits = select file, span from \"syntax-tree\";\nemit hits subject \"file\" key(\"span\");"
            .to_owned(),
    ))
}
