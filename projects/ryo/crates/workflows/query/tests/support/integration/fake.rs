//! Shared integration-test doubles and builders used by integration test binaries.
use super::{
    catalog, cross_file_parts,
    language::EmptyLanguage,
    plan, snapshots,
    tables::{Store, TestTable},
    visit,
};
use core::marker::PhantomData;
use instrumentation::{Instruments, Off};
use ryo_engine::answers::types::AnswerWords;
use ryo_engine::completeness::types::CompletenessParts;
use ryo_engine::file_lend::interface::{
    FileLendServicePort, NoLendServicePort, ReaderLendServicePort,
};
use ryo_engine::file_visit::types::{FileDemand, ScanScratch};
use ryo_engine::missing::interface::MissingServicePort;
use ryo_engine::project_tables::interface::ProjectTablesServicePort;
use ryo_engine::scan::interface::CrossFileSinkServicePort;
use ryo_engine::scan::types::{
    FileAnswers, FileRead, RuleAnswer, RuleCount, RuleOutcome, ScanCounters, ScanFile, ScanResult,
};
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{FilePath, RootPath, ToolMessage};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, TypedReaderServicePort, VisitServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::VisitRequest;
use ryo_operators::run::interface::RunServicePort;
use ryo_plan::lower::errors::{RuleIdSchemaError, WrittenText};
use ryo_plan::lower::schema::RuleId;
use ryo_programs::load::interface::LoadServicePort;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    QueryConfig, QueryCrossFileWiring, QueryDiagnostic, QueryEvaluateWiring, QueryEvaluation,
    QueryFiles, QueryHeadingsSelection, QueryLanguages, QueryLocations, QueryPacks, QueryPrograms,
    QueryProjects, QueryReaders, QueryRule, QuerySources, QueryTransfer, QueryWiring,
    QueryWorkersSetup, RefusalAttribution, RefusalSelection, RuleApplicability, RulePathFilter,
};
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::errors::QueryBundleError;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count};
use ryo_tree::locate::interface::LocateServicePort;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Minimal [`MissingServicePort`] helper for integration tests and replays.
#[derive(Clone, Debug, Default)]
struct NoopMissing;

impl MissingServicePort for NoopMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// No-op reader session for [`EmptyReader`].
pub(crate) struct EmptyVisit<'a, C>(PhantomData<(&'a mut EmptyReader, &'a mut C)>);

impl<'a, C> From<(&'a mut EmptyReader, &'a mut C)> for EmptyVisit<'a, C> {
    fn from(_: (&'a mut EmptyReader, &'a mut C)) -> Self {
        Self(PhantomData)
    }
}

impl<C: NumberedConsumerServicePort> VisitServicePort for EmptyVisit<'_, C> {
    fn visit(&mut self, _visit: VisitRequest<'_>, _symbols: &mut Symbols) -> Result<(), WalkError> {
        Ok(())
    }
}

/// No-op typed reader for empty-language integration tests.
pub(crate) struct EmptyReader;

impl TypedReaderServicePort for EmptyReader {
    type Session<'a, C>
        = EmptyVisit<'a, C>
    where
        C: NumberedConsumerServicePort + 'a;

    fn release_tree(&mut self) {}
}

/// No-op whole-file opener for empty-language integration tests where files run via `NoLend`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EmptyOpeners<I>(pub(crate) I);

impl<I: Instruments> WholeFileOpenersServicePort for EmptyOpeners<I> {
    type Instruments = I;
    type Reader<'s>
        = EmptyReader
    where
        Self: 's;

    fn open(&self, _language: LanguageNumber) -> Self::Reader<'_> {
        EmptyReader
    }
}

/// Session implementing [`NoLendServicePort`] and [`ReaderLendServicePort`] for [`ScriptedFileLend`].
pub(crate) struct ScriptedLendSession<'a, Lend, O> {
    /// Owning scripted file-lend double.
    lend: &'a Lend,
    /// File project observation port supplied by the pipeline.
    observe: &'a O,
}

impl<'a, 's, I, F, L, X, Exec, P, O>
    From<(
        &'a ScriptedFileLend<I, F>,
        &'a mut ScanScratch<'s, Store, L, (), I, Exec>,
        &'a mut X,
        &'a [P],
        &'a O,
    )> for ScriptedLendSession<'a, ScriptedFileLend<I, F>, O>
where
    's: 'a,
    I: Instruments + 'a,
    L: LocateServicePort + 'a,
    P: ProjectTablesServicePort<I> + 'a,
    O: FileProjectServicePort + 'a,
    X: CrossFileSinkServicePort<Store, I> + 'a,
    Exec: RunServicePort<Store> + 'a,
{
    fn from(
        parts: (
            &'a ScriptedFileLend<I, F>,
            &'a mut ScanScratch<'s, Store, L, (), I, Exec>,
            &'a mut X,
            &'a [P],
            &'a O,
        ),
    ) -> Self {
        Self {
            lend: parts.0,
            observe: parts.4,
        }
    }
}

impl<'a, 's, I, F, L, X, Exec, R, P, O>
    From<(
        &'a ScriptedFileLend<I, F>,
        &'a mut ScanScratch<'s, Store, L, (), I, Exec>,
        &'a mut X,
        &'a mut R,
        &'a [P],
        &'a O,
    )> for ScriptedLendSession<'a, ScriptedFileLend<I, F>, O>
where
    's: 'a,
    I: Instruments + 'a,
    L: LocateServicePort + 'a,
    P: ProjectTablesServicePort<I> + 'a,
    O: FileProjectServicePort + 'a,
    X: CrossFileSinkServicePort<Store, I> + 'a,
    Exec: RunServicePort<Store> + 'a,
    R: TypedReaderServicePort + 'a,
{
    fn from(
        parts: (
            &'a ScriptedFileLend<I, F>,
            &'a mut ScanScratch<'s, Store, L, (), I, Exec>,
            &'a mut X,
            &'a mut R,
            &'a [P],
            &'a O,
        ),
    ) -> Self {
        Self {
            lend: parts.0,
            observe: parts.5,
        }
    }
}

impl<I, F, O> ScriptedLendSession<'_, ScriptedFileLend<I, F>, O>
where
    F: Fn(&str, u64) -> RuleAnswer<TestTable> + Send + Sync,
    O: FileProjectServicePort,
{
    /// Runs the scripted per-file callback and optionally records an entry observation.
    fn run_scripted(
        &self,
        file: &ScanFile<'_>,
        findings: &mut FileAnswers<TestTable>,
    ) -> ScanResult {
        let _prev = self.lend.scans.fetch_add(1_usize, Ordering::SeqCst);
        if self.lend.observe_entries {
            let _observed = self.observe.entry(Path::new(file.path.as_ref()));
        }
        let len = match file.read {
            FileRead::Available { bytes, .. } => {
                let raw: &[u8] = bytes.into();
                u64::try_from(raw.len()).unwrap_or(u64::MAX)
            }
            FileRead::Missing(_) | FileRead::Unreadable(_) => 0_u64,
        };
        let path_str = file.path.as_ref();
        for enabled in file.rules.rules {
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: (self.lend.answer)(path_str, len),
            });
        }
        ScanResult {
            counters: ScanCounters {
                files_lent: Count::from(1_usize),
                evaluated: RuleCount::from(
                    u64::try_from(file.rules.rules.len()).unwrap_or(u64::MAX),
                ),
                ..ScanCounters::default()
            },
            status: Ok(()),
        }
    }
}

impl<I, F, O> NoLendServicePort<TestTable> for ScriptedLendSession<'_, ScriptedFileLend<I, F>, O>
where
    F: Fn(&str, u64) -> RuleAnswer<TestTable> + Send + Sync,
    O: FileProjectServicePort,
{
    fn evaluate_no_lend(
        self,
        file: &ScanFile<'_>,
        _demand: &FileDemand,
        findings: &mut FileAnswers<TestTable>,
    ) -> ScanResult {
        self.run_scripted(file, findings)
    }
}

impl<I, F, O> ReaderLendServicePort<TestTable>
    for ScriptedLendSession<'_, ScriptedFileLend<I, F>, O>
where
    F: Fn(&str, u64) -> RuleAnswer<TestTable> + Send + Sync,
    O: FileProjectServicePort,
{
    fn visit_with_reader(
        self,
        file: &ScanFile<'_>,
        _demand: &FileDemand,
        findings: &mut FileAnswers<TestTable>,
    ) -> ScanResult {
        self.run_scripted(file, findings)
    }
}

/// Scripted [`FileLendServicePort`] plugged directly into `ryo_query::factory::new`.
#[derive(Clone, Debug)]
pub(crate) struct ScriptedFileLend<I, F> {
    /// Total scanned files observed.
    pub(crate) scans: Arc<AtomicUsize>,
    /// Whether each scanned file also queries `observe.entry(...)`.
    pub(crate) observe_entries: bool,
    /// Callback computing synthetic per-file answers.
    pub(crate) answer: F,
    /// Measurement instruments supplied by the caller.
    pub(crate) instruments: I,
}

impl<I, F> FileLendServicePort<Store, I> for ScriptedFileLend<I, F>
where
    I: Instruments,
    F: Fn(&str, u64) -> RuleAnswer<TestTable> + Send + Sync,
{
    fn instruments(&self) -> &I {
        &self.instruments
    }

    type Session<'a, 's, L, X, Exec, P, O>
        = ScriptedLendSession<'a, Self, O>
    where
        's: 'a,
        Self: 'a,
        Store: 'a,
        I: 'a,
        L: LocateServicePort + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProjectServicePort + 'a,
        X: CrossFileSinkServicePort<Store, I> + 'a,
        Exec: RunServicePort<Store> + 'a;

    type Visit<'a, 's, L, X, Exec, R, P, O>
        = ScriptedLendSession<'a, Self, O>
    where
        's: 'a,
        Self: 'a,
        Store: 'a,
        I: 'a,
        L: LocateServicePort + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProjectServicePort + 'a,
        X: CrossFileSinkServicePort<Store, I> + 'a,
        Exec: RunServicePort<Store> + 'a,
        R: TypedReaderServicePort + 'a;
}

/// Constructs a real [`QueryUseCase`] via `ryo_query::factory::new` backed by [`ScriptedFileLend`].
pub(crate) fn build_scripted_use_case<Ld, F, Rf, Hd, I>(
    load: Ld,
    observe_entries: bool,
    answer: F,
    config: QueryConfig,
    refusal: RefusalSelection<Rf>,
    headings: QueryHeadingsSelection<Hd>,
    kit: I,
) -> (impl QueryUseCase, Arc<AtomicUsize>)
where
    Ld: LoadServicePort + Send + Sync,
    F: Fn(&str, u64) -> RuleAnswer<TestTable> + Send + Sync,
    Rf: Fn(&RyoQlQuery, &[HostedRelation]) -> RefusalAttribution + Send + Sync,
    Hd: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
    I: Instruments,
{
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let words = catalog::dictionaries(kit.clone());
    let cf = cross_file_parts::cross_file_wiring(
        Arc::new(Store),
        Arc::new(EmptyLanguage(kit.clone())),
        NoopMissing,
        &words,
        kit.clone(),
    );
    let binder = ryo_programs::bind::factory::new(
        plan::lower(kit.clone()),
        ryo_operators::prepare::concepts::logical_program::factory::new(kit.clone()),
        plan::prepare(catalog::dictionaries(Off), Off),
        ryo_programs::bind::concepts::classification::factory::new(
            catalog::catalog(Off),
            words.clone(),
            kit.clone(),
        ),
        ryo_programs::bind::concepts::binding_merge::factory::new(kit.clone()),
        words.clone(),
        kit.clone(),
    );
    let (visit_svc, _real_lend) = visit::visit_and_lend(Store, binder, kit.clone());
    let lend = ScriptedFileLend {
        scans: Arc::clone(&scans),
        observe_entries,
        answer,
        instruments: kit.clone(),
    };
    let wiring = QueryWiring {
        files: QueryFiles {
            workers: QueryWorkersSetup {
                visit: visit_svc,
                lend,
            },
            sources: QuerySources {
                openers: EmptyOpeners(kit.clone()),
                population: cf.population,
            },
        },
        programs: QueryPrograms {
            languages: QueryLanguages {
                dictionaries: words,
                language: EmptyLanguage(kit.clone()),
            },
            packs: QueryPacks {
                load,
                snapshots: snapshots::program_snapshots(kit.clone()),
            },
        },
    };
    let cross_file = QueryCrossFileWiring {
        transfer: QueryTransfer {
            stores: cf.stores,
            carry: cf.carry,
        },
        projects: QueryProjects {
            project_collect: cf.project_collect,
            readers: QueryReaders {
                framing: cf.framing,
                last_reader: cf.last_reader,
            },
        },
    };
    let prefix = cf.prefix;
    let worker_kit = kit.clone();
    let evaluate = QueryEvaluateWiring {
        engine: QueryEvaluation {
            services: cf.evaluate_services,
            completeness: CompletenessParts {
                runner: move |store| {
                    cross_file_parts::runner_with_prefix(store, prefix.clone(), worker_kit.clone())
                },
                operators: cf.operators,
                classifier: cf.classifier,
            },
        },
        source: QueryLocations {
            locate: cf.locate,
            trees: cf.trees,
        },
    };
    let use_case =
        ryo_query::factory::new(wiring, cross_file, evaluate, config, refusal, headings, kit);
    (use_case, scans)
}

/// Emits one numeric row carrying the file's byte length at `(1, 1)`.
pub(crate) fn byte_length_answer(_path: &str, len: u64) -> RuleAnswer<TestTable> {
    RuleAnswer::Rows {
        rows: TestTable::from_rows(
            vec![CellKind::Number],
            vec![(vec![CellWord::from(len)], 1_u32, 1_u32)],
        ),
        words: AnswerWords::default(),
        partial: Vec::new(),
    }
}

/// Parses a `RyoQlQuery` from raw source text.
pub(crate) fn make_query(text: &str) -> Result<RyoQlQuery, QueryBundleError> {
    RyoQlQuery::try_from(QueryView::from(text))
}

/// Builds a valid [`RuleId`] from `&str`.
pub(crate) fn rule_id(name: &str) -> Result<RuleId, RuleIdSchemaError> {
    RuleId::try_from(WrittenText::from(name.to_owned()))
}

/// Wraps one `RyoQlQuery` into a default [`QueryRule`].
pub(crate) fn named_query(query: RyoQlQuery) -> QueryRule {
    QueryRule {
        observations: Vec::new(),
        query,
        applicability: RuleApplicability::Always,
        parameters: BTreeMap::new(),
        path_filter: RulePathFilter::default(),
    }
}
