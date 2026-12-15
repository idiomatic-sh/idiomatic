//! Minimal contract fixture exercising `LoadService` and `BindService` measuring points.

use crate::recorder::Recorder;
use ryo_operators::{
    LogicalProgram, OperatorFault, PlanNodeId, Prepare, PreparedProgram, RuleOrdinal, StepNumber,
};
use ryo_plan::{
    lower::errors::PlanError,
    lower::interface::Lower,
    lower::types::{
        BindingNumber, BindingSlice, ContextObservation, EmitSubject, JudgedQuery, LowerRequest,
        ObservationProducer, Plan, PlanEmit, PlannedRule, RuleEmit, RuleId, RuleRole, StepNodes,
        UnplannedRule, WorkerRule, WrittenText,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::bind::service::{BindEnv, BindService};
use ryo_programs::load::service::{LoadEnv, LoadService, symbols};
use ryo_programs::{
    Bind as _, BindLanguage, BindRequest, Load as _, LoadRequest, PackSource, RuleSource,
};
use ryo_relations::{CatalogService, TermsService, description::types::KindVocabularies};
use ryo_ryoql::{
    CheckedQuery, ObservationName, Parse, ParseService, ParsedModules, QueryModuleCatalog,
    QueryText, RuleProgram, RuleText, RyoQlSyntaxEnv, RyoQlSyntaxService, UnreadFragment,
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

/// Minimal parser double using `ryo_ryoql::ParseService` to parse written rules cleanly.
#[derive(Clone, Default)]
struct ContractParse;

impl Parse for ContractParse {
    fn modules(&self, _catalog: &QueryModuleCatalog) -> Result<ParsedModules, UnreadFragment> {
        Ok(ParsedModules::default())
    }

    fn rules(&self, rules: &[&RuleText]) -> Vec<RuleProgram> {
        let parser = ParseService::new(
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
        );
        parser.rules(rules)
    }
}

/// Minimal lowering double returning one planned rule (`ord0`) and one unplanned rule (`ord1`).
#[derive(Clone)]
struct ContractLower {
    /// Lowered plan returned by `Lower::lower`.
    plan: Plan,
}

impl Lower for ContractLower {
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
        then(&graph, ryo_plan::lower::service::step_nodes(mappings))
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

/// Contract environment implementing both `LoadEnv` and `BindEnv`.
struct ContractEnv<D>(std::marker::PhantomData<D>);

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>> LoadEnv
    for ContractEnv<D>
{
    type Dictionaries = D;
    type Parse = ContractParse;
    type Lower = ContractLower;
    type Prepare = ContractPrepare;
    type Terms = TermsService;
    type Instruments = Recorder;
}

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>> BindEnv
    for ContractEnv<D>
{
    type Dictionaries = D;
    type Lower = ContractLower;
    type Prepare = ContractPrepare;
    type Catalog = CatalogService;
    type Instruments = Recorder;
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

/// Exercise one load and one bind through `recorder` producing accepted and refused outcomes.
pub(crate) fn run_contract_session(recorder: &Recorder) {
    let ord0 = RuleOrdinal::from(0_u32);
    let ord1 = RuleOrdinal::from(1_u32);
    let lower = ContractLower {
        plan: contract_plan(ord0, ord1),
    };
    let service = LoadService::<ContractEnv<_>>::new(
        ContractParse,
        lower.clone(),
        ContractPrepare,
        TermsService,
        ryo_symbols::factory::new(recorder.clone()),
        recorder.clone(),
    );
    let binder = BindService::<ContractEnv<_>>::new(
        lower,
        ContractPrepare,
        CatalogService,
        ryo_symbols::factory::new(recorder.clone()),
        recorder.clone(),
    );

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
    let loaded = service.load(LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &[],
    });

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
    let mut dict =
        ryo_symbols::factory::new(instrumentation::Off).seeded(symbols(&loaded.programs));
    let _bound = binder.bind(
        &loaded.programs,
        BindRequest {
            language: BindLanguage::Unclaimed,
            bindings: &bind_rules,
            kind_words: &[],
        },
        &mut dict,
    );
}
