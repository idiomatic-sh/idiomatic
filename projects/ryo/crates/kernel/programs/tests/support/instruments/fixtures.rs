//! Minimal contract fixture exercising `LoadServicePort` and `BindService` measuring points.

use crate::recorder::Recorder;
use ryo_operators::{
    LogicalProgram, OperatorFault, PlanNodeId, Prepare, PreparedProgram, RuleOrdinal, StepNumber,
};
use ryo_plan::{
    lower::errors::PlanError,
    lower::interface::LowerServicePort,
    lower::types::{
        BindingNumber, BindingSlice, ContextObservation, EmitSubject, JudgedQuery, LowerRequest,
        ObservationProducer, Plan, PlanEmit, PlannedRule, RuleEmit, RuleId, RuleRole, StepNodes,
        UnplannedRule, WorkerRule, WrittenText,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::selection::interface::SelectionServicePort as _;

use ryo_programs::symbols;
use ryo_programs::{
    BindLanguage, BindRequest, LoadRequest, PackSource, RuleSource,
    bind::interface::BindServicePort, load::interface::LoadServicePort,
};
use ryo_relations::{CatalogService, TermsService, description::types::KindVocabularies};
use ryo_ryoql::{
    CheckedQuery, ObservationName, QueryText, RuleText, RyoQlSyntaxEnv, RyoQlSyntaxService,
    parse::interface::ParseServicePort,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::{
    schema::ColumnNumber,
    types::{CellWord, Count},
};
use std::collections::{BTreeMap, HashMap};

/// Syntax environment for the contract fixture's real parser.
struct ContractSyntaxEnv;

impl RyoQlSyntaxEnv for ContractSyntaxEnv {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = instrumentation::Off;
}

/// Minimal lowering double returning one planned rule (`ord0`) and one unplanned rule (`ord1`).
#[derive(Clone)]
struct ContractLower {
    /// Lowered plan returned by `LowerServicePort::lower`.
    plan: Plan,
}

impl LowerServicePort for ContractLower {
    fn lower(&self, _request: LowerRequest<'_>) -> Plan {
        self.plan.clone()
    }

    fn logical<T>(
        &self,
        _plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> T,
    ) -> T {
        let graph = ryo_operators::prepare::service::logical_program();
        let mut mappings = BTreeMap::new();
        for worker in rules {
            let _prev = mappings.insert(worker.binding, vec![PlanNodeId::from(0_u32)]);
        }
        then(&graph, StepNodes::from(mappings))
    }

    fn judge(
        &self,
        _query: &CheckedQuery,
        _kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        Err(PlanError::MissingEmit)
    }
}

/// Minimal prepare double returning an empty `PreparedProgram`.
#[derive(Clone, Default)]
struct ContractPrepare;

impl Prepare for ContractPrepare {
    fn prepare(
        &self,
        _program: &LogicalProgram<'_>,
        _kind_words: &[CellWord],
        _symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        Ok(PreparedProgram::default())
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
            steps: Vec::new(),
            emit: RuleEmit::Written(PlanEmit {
                step: StepNumber::from(0_usize),
                subject: EmitSubject::from("file".to_owned()),
                key: Vec::new(),
                subject_column: ColumnNumber::from(0_u32),
            }),
            cut: RuleCut::FileLocal,
            slice: RuleSlice::Unsliced,
            scopes: Vec::new(),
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
    ryo_ryoql::factory::new(
        RyoQlSyntaxService::<ContractSyntaxEnv>::new(
            ryo_ryoql::ProgramTextService::new(
                ryo_ryoql::ProgramLineService::new(
                    ryo_ryoql::QuerySyntaxService::new(
                        ryo_ryoql::QueryTokensService::new(instrumentation::Off),
                        instrumentation::Off,
                    ),
                    ryo_ryoql::QueryTokensService::new(instrumentation::Off),
                    instrumentation::Off,
                ),
                ryo_ryoql::ProgramIdentityService::new(instrumentation::Off),
                instrumentation::Off,
            ),
            instrumentation::Off,
        ),
        instrumentation::Off,
    )
}
/// The same two ordinals drive loading and binding.
fn ordinals() -> [RuleOrdinal; 2] {
    [0_u32, 1_u32].map(RuleOrdinal::from)
}
/// Select the production loader after the fixtures have been assembled.
pub(crate) fn loader<I>(kit: I) -> impl LoadServicePort
where
    I: instrumentation::Instruments,
{
    ryo_programs::factory::new(loader_parts(kit)).loader()
}
/// Provide selected collaborators separately to isolate assembly.
pub(crate) fn loader_parts<I>(
    kit: I,
) -> ryo_programs::selection::types::LoadParts<
    impl ParseServicePort,
    impl LowerServicePort,
    impl Prepare + Send,
    TermsService,
    CatalogService,
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    I,
>
where
    I: instrumentation::Instruments,
{
    let [ord0, ord1] = ordinals();
    ryo_programs::selection::types::LoadParts {
        parse: parser(),
        lower: ContractLower {
            plan: contract_plan(ord0, ord1),
        },
        prepare: ContractPrepare,
        terms: TermsService,
        catalog: CatalogService,
        dictionaries: ryo_symbols::factory::new(kit.clone()),
        instruments: kit,
    }
}
/// Install the selected lowerer and preparation policy.
pub(crate) fn binder(kit: impl instrumentation::Instruments) -> impl BindServicePort {
    let [ord0, ord1] = ordinals();
    ryo_programs::factory::new(ryo_programs::selection::types::BindParts {
        lower: ContractLower {
            plan: contract_plan(ord0, ord1),
        },
        prepare: ContractPrepare,
        catalog: CatalogService,
        dictionaries: ryo_symbols::factory::new(kit.clone()),
        instruments: kit,
    })
    .binder()
}
/// Submit one planned rule and one authored refusal.
pub(crate) fn load(service: &impl LoadServicePort) -> ryo_programs::LoadedRules {
    let [ord0, ord1] = ordinals();
    let catalog =
        ryo_ryoql::ryo_ql_syntax::service::query_module_catalog_try_new(std::iter::empty())
            .unwrap_or_else(|err| panic!("empty catalog: {err}"));
    let id0 = RuleId::try_from(WrittenText::from("r0".to_owned()))
        .unwrap_or_else(|err| panic!("valid rule id: {err}"));
    let id1 = RuleId::try_from(WrittenText::from("r1".to_owned()))
        .unwrap_or_else(|err| panic!("valid rule id: {err}"));
    let text = RuleText::Written(QueryText::from(
        "let hits = select file, span from \"syntax-tree\";\nemit hits subject \"file\" key(\"span\");"
            .to_owned(),
    ));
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
pub(crate) fn bind(
    binder: &impl BindServicePort,
    programs: &ryo_programs::Programs,
) -> ryo_programs::BoundPrograms {
    prepare_bind(binder, programs)()
}

/// Seed the worker dictionary before measuring ordinary bindings.
pub(crate) fn prepare_bind<'a>(
    binder: &'a impl BindServicePort,
    programs: &'a ryo_programs::Programs,
) -> impl FnOnce() -> ryo_programs::BoundPrograms + 'a {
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
    let mut dict = ryo_symbols::factory::new(instrumentation::Off).seeded(symbols(programs));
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
pub(crate) fn codec() -> impl ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort
{
    use instrumentation::Off;
    use ryo_operators::worker::interface::WorkerServicePort as _;
    use ryo_table::table::interface::TableServicePort as _;
    use ryo_tree::trees::interface::TreesServicePort as _;
    let tables = ryo_table::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default());
    let trees = ryo_tree::factory::new(Off, tables.row_lookup());
    let plan_codec = ryo_operators::factory::new(Off, trees.lookup().clone()).snapshots();
    ryo_programs::factory::new(ryo_programs::selection::types::SnapshotParts {
        plan_codec,
        dictionaries: ryo_symbols::factory::new(Off),
        instruments: Off,
    })
    .snapshots()
}
/// A non-empty dictionary with a distinct reserved spelling.
pub(crate) fn seeded() -> ryo_programs::Programs {
    let dictionaries = ryo_symbols::factory::new(instrumentation::Off);
    let mut words = dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let _first = dictionaries.intern(&mut words, b"first".as_slice().into());
    let absent = dictionaries.reserve(&mut words, b"".as_slice().into());
    ryo_programs::programs(dictionaries.freeze(words), absent, Vec::new(), Vec::new())
}
