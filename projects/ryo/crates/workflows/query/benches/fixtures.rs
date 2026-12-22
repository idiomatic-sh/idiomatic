// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive shared replay harness, real program loaders, scripted FileLend sessions, and language doubles backing all 49 component replays and provider variant benchmarks.

//! Shared replay harness builders, real program loaders, and corpus language doubles for `ryo_query`
//! component replays and provider variant benchmarks.
use crate::catalog;
use crate::cross_file_parts;
use crate::language::EmptyLanguage;
use crate::loader;
use crate::plan;
use crate::snapshots;
use crate::tables::{Store, TestTable};
use crate::visit;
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
    ExecutablePermission, FileAnswers, FileRead, RuleAnswer, RuleCount, RuleOutcome, ScanCounters,
    ScanFile, ScanResult,
};
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_language::TokenDemand;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    Bytes, FilePath, FixedNames, ManifestName, ObservedEntries, ObservedEntryState,
    PrimaryFileRole, ProjectEntries, ProjectSearchScope, RootPath, SourcePath, ToolMessage,
};
use ryo_language::connection as language_connection;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::{
    LanguageNumber, ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, TypedReaderServicePort, VisitServicePort,
};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, LinkedName, LinkedNames, ParseConfigurationIdentity, SkippedDirectory,
    UnknownReasons, WalkKinds, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::FillDemand;
use ryo_language::connection::types::{
    Coverage, FileRelation, LanguageBuild, LanguageConnection, ProjectUse, Recognition,
    RenderSupport, VisitRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{StepCount, TextCarriage};
use ryo_programs::load::errors::RuleRefusal;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::{LoadRequest, LoadedRules, PackSource, RefusedRule, RuleSource};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    EmptyHeadings, QueryConfig, QueryCrossFileWiring, QueryEvaluateWiring, QueryEvaluation,
    QueryFiles, QueryHeadingsSelection, QueryLanguages, QueryLocations, QueryPacks, QueryPrograms,
    QueryProjects, QueryReaders, QuerySources, QueryTransfer, QueryWiring, QueryWorkersSetup,
    RefusalSelection, UnspannedRefusal,
};
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{
    KindVocabularies, KindVocabulary, KindWord, LanguageName, RelationName,
};
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::QueryText;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{CellKind, CellWord, Count, NameText};
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::tree_read::types::KindBits;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Real RyoQL program loader shared across replays and benchmarks.
pub(crate) fn real_loader() -> impl LoadServicePort {
    loader::load(Off)
}

/// Translates short corpus fixture descriptors into real RyoQL queries and delegates to
/// [`real_loader`].
#[derive(Clone, Default)]
pub(crate) struct ReplayProgramsLoad {
    /// Total `load` calls observed across this loader instance.
    pub(crate) calls: Arc<AtomicUsize>,
}

impl ReplayProgramsLoad {
    /// Constructs a new replay loader with zero recorded calls.
    pub(crate) fn new() -> Self {
        Self::default()
    }
}

/// Maps short corpus fixture rule descriptors onto real RyoQL source text.
fn expand_descriptor(raw: &str) -> String {
    match raw {
        "filesystem.line-count" => {
            "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);"
                .to_owned()
        }
        "cross_file" => {
            "let files = select path from \"filesystem.file\";\nemit files subject path key(path);"
                .to_owned()
        }
        other => other.to_owned(),
    }
}

impl LoadServicePort for ReplayProgramsLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let mut synthetic_refused = Vec::new();
        let translated_texts: Vec<Vec<(usize, RuleText)>> = request
            .packs
            .iter()
            .map(|pack| {
                pack.rules
                    .iter()
                    .enumerate()
                    .filter_map(|(ix, rule)| match rule.text {
                        RuleText::Written(text) if text.as_ref() == "???" => {
                            synthetic_refused.push(RefusedRule {
                                rule: rule.ordinal,
                                refusal: RuleRefusal::UnknownRelation {
                                    name: RelationName::from("broken".to_owned()),
                                },
                            });
                            None
                        }
                        RuleText::Written(text) => {
                            let expanded = expand_descriptor(text.as_ref());
                            Some((ix, RuleText::Written(QueryText::from(expanded))))
                        }
                        RuleText::Missing => Some((ix, RuleText::Missing)),
                    })
                    .collect()
            })
            .collect();
        let translated_rules: Vec<Vec<RuleSource<'_>>> = request
            .packs
            .iter()
            .zip(&translated_texts)
            .map(|(pack, texts)| {
                texts
                    .iter()
                    .filter_map(|(ix, text)| {
                        pack.rules.get(*ix).map(|rule| RuleSource {
                            rule: rule.rule,
                            role: rule.role,
                            text,
                            parameters: rule.parameters,
                            observes: rule.observes,
                            ordinal: rule.ordinal,
                            tables: rule.tables,
                        })
                    })
                    .collect()
            })
            .collect();
        let translated_packs: Vec<PackSource<'_>> = request
            .packs
            .iter()
            .zip(&translated_rules)
            .map(|(pack, rules)| PackSource {
                modules: pack.modules,
                rules: rules.as_slice(),
            })
            .collect();
        let real = real_loader();
        let mut loaded = real.load(LoadRequest {
            packs: translated_packs.as_slice(),
            hosted: request.hosted,
            languages: request.languages,
        });
        loaded.refused.extend(synthetic_refused);
        loaded.refused.sort_by_key(|entry| entry.rule);
        loaded
    }
}

/// Minimal [`MissingServicePort`] helper for replay cross-file wiring.
#[derive(Clone, Debug, Default)]
struct NoopMissing;

impl MissingServicePort for NoopMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// No-op reader session for [`ReplayReader`].
pub(crate) struct ReplayVisit<'a, C>(PhantomData<(&'a mut ReplayReader, &'a mut C)>);

impl<'a, C> From<(&'a mut ReplayReader, &'a mut C)> for ReplayVisit<'a, C> {
    fn from(_: (&'a mut ReplayReader, &'a mut C)) -> Self {
        Self(PhantomData)
    }
}

impl<C: NumberedConsumerServicePort> VisitServicePort for ReplayVisit<'_, C> {
    fn visit(&mut self, _visit: VisitRequest<'_>, _symbols: &mut Symbols) -> Result<(), WalkError> {
        Ok(())
    }
}

/// No-op typed reader for empty-language replays.
pub(crate) struct ReplayReader;

impl TypedReaderServicePort for ReplayReader {
    type Session<'a, C>
        = ReplayVisit<'a, C>
    where
        C: NumberedConsumerServicePort + 'a;

    fn release_tree(&mut self) {}
}

/// Whole-file openers double for replay scans.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ReplayOpeners<I>(pub(crate) I);

impl<I: Instruments> WholeFileOpenersServicePort for ReplayOpeners<I> {
    type Instruments = I;
    type Reader<'s>
        = ReplayReader
    where
        Self: 's;

    fn open(&self, _language: LanguageNumber) -> Self::Reader<'_> {
        ReplayReader
    }
}

/// Observed file read recorded by [`ReplayFileLend`] for corpus replay verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ObservedFile {
    /// Repository-relative path supplied to the scan worker.
    pub(crate) path: String,
    /// Raw bytes supplied to the scan worker.
    pub(crate) bytes: Vec<u8>,
    /// Single-path project observation state.
    pub(crate) entry_state: ObservedEntryState,
    /// Whether `entries(&[path])` agreed with `entry(path)`.
    pub(crate) batch_matched: bool,
    /// Whether `search_scope()` matched `Undeclared`.
    pub(crate) scope_undeclared: bool,
    /// Whether the scanned file carried executable permission bits.
    pub(crate) executable: bool,
}

/// Session implementing [`NoLendServicePort`] and [`ReaderLendServicePort`] for [`ReplayFileLend`].
pub(crate) struct ReplayLendSession<'a, I, O> {
    /// Owning replay file-lend double.
    lend: &'a ReplayFileLend<I>,
    /// File project observation port supplied by the pipeline.
    observe: &'a O,
}

impl<'a, 's, I, L, X, Exec, P, O>
    From<(
        &'a ReplayFileLend<I>,
        &'a mut ScanScratch<'s, Store, L, (), I, Exec>,
        &'a mut X,
        &'a [P],
        &'a O,
    )> for ReplayLendSession<'a, I, O>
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
            &'a ReplayFileLend<I>,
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

impl<'a, 's, I, L, X, Exec, R, P, O>
    From<(
        &'a ReplayFileLend<I>,
        &'a mut ScanScratch<'s, Store, L, (), I, Exec>,
        &'a mut X,
        &'a mut R,
        &'a [P],
        &'a O,
    )> for ReplayLendSession<'a, I, O>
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
            &'a ReplayFileLend<I>,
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

impl<I, O> ReplayLendSession<'_, I, O>
where
    O: FileProjectServicePort,
{
    /// Executes one replay file scan and records optional observations and counters.
    fn run_file(&self, file: &ScanFile<'_>, findings: &mut FileAnswers<TestTable>) -> ScanResult {
        let prev = self.lend.scans.fetch_add(1_usize, Ordering::SeqCst);
        let entry_state = self.observe.entry(Path::new(file.path.as_ref()));
        let (raw_bytes, executable): (Vec<u8>, bool) = match file.read {
            FileRead::Available {
                bytes, executable, ..
            } => {
                let raw: &[u8] = bytes.into();
                (raw.to_vec(), executable == ExecutablePermission::Executable)
            }
            FileRead::Missing(_) | FileRead::Unreadable(_) => (Vec::new(), false),
        };
        if let Some(sink) = &self.lend.observed {
            let batch = self
                .observe
                .entries(&[FilePath::from(file.path.as_ref().to_owned())]);
            let batch_matched = matches!(
                batch.as_ref(),
                [entry] if entry.path.as_ref() == file.path.as_ref() && entry.state == entry_state
            );
            let scope_undeclared = *self.observe.search_scope() == ProjectSearchScope::Undeclared;
            sink.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(ObservedFile {
                    path: file.path.as_ref().to_owned(),
                    bytes: raw_bytes.clone(),
                    entry_state,
                    batch_matched,
                    scope_undeclared,
                    executable,
                });
        }
        let lines = u64::try_from(
            raw_bytes
                .split(|byte| *byte == b'\n')
                .count()
                .saturating_sub(1_usize),
        )
        .unwrap_or(u64::MAX);
        for enabled in file.rules.rules {
            let rows = TestTable::from_rows(
                vec![CellKind::Number],
                vec![(vec![CellWord::from(lines)], 1_u32, 1_u32)],
            );
            let width = usize::from(rows.width());
            assert_eq!(
                width, 3_usize,
                "single-column line-count answer table with line/column has width 3"
            );
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Rows {
                    rows,
                    words: AnswerWords::default(),
                    partial: Vec::new(),
                },
            });
        }
        let (step_runs, nodes_made) = if prev == 0_usize {
            (
                StepCount::from(self.lend.counters.step_runs),
                StepCount::from(self.lend.counters.nodes_made),
            )
        } else {
            (StepCount::from(0_u64), StepCount::from(0_u64))
        };
        ScanResult {
            counters: ScanCounters {
                files_lent: Count::from(1_usize),
                evaluated: RuleCount::from(
                    u64::try_from(file.rules.rules.len()).unwrap_or(u64::MAX),
                ),
                step_runs,
                nodes_made,
                ..ScanCounters::default()
            },
            status: Ok(()),
        }
    }
}

impl<I, O> NoLendServicePort<TestTable> for ReplayLendSession<'_, I, O>
where
    O: FileProjectServicePort,
{
    fn evaluate_no_lend(
        self,
        file: &ScanFile<'_>,
        _demand: &FileDemand,
        findings: &mut FileAnswers<TestTable>,
    ) -> ScanResult {
        self.run_file(file, findings)
    }
}

impl<I, O> ReaderLendServicePort<TestTable> for ReplayLendSession<'_, I, O>
where
    O: FileProjectServicePort,
{
    fn visit_with_reader(
        self,
        file: &ScanFile<'_>,
        _demand: &FileDemand,
        findings: &mut FileAnswers<TestTable>,
    ) -> ScanResult {
        self.run_file(file, findings)
    }
}

/// Optional synthetic operator counters injected once per replay run for node-counter replays.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ReplayCounters {
    /// Executed plan steps attributed to the first scanned file.
    pub(crate) step_runs: u64,
    /// Constructed nodes attributed to the first scanned file.
    pub(crate) nodes_made: u64,
}

/// Replay [`FileLendServicePort`] emitting newline-count rows and recording optional file
/// observations through `ryo_query::factory::new`.
#[derive(Clone, Debug)]
pub(crate) struct ReplayFileLend<I> {
    /// Total files scanned by this lend instance.
    pub(crate) scans: Arc<AtomicUsize>,
    /// Optional sink capturing file paths, bytes, and observation checks.
    pub(crate) observed: Option<Arc<Mutex<Vec<ObservedFile>>>>,
    /// Optional counters attributed to the first scanned file in this run.
    pub(crate) counters: ReplayCounters,
    /// Measurement instruments supplied by the caller.
    pub(crate) instruments: I,
}

impl<I> FileLendServicePort<Store, I> for ReplayFileLend<I>
where
    I: Instruments,
{
    fn instruments(&self) -> &I {
        &self.instruments
    }

    type Session<'a, 's, L, X, Exec, P, O>
        = ReplayLendSession<'a, I, O>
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
        = ReplayLendSession<'a, I, O>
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

/// Minimal walk engine supplying `SyntaxTree` with kinds `["entry", "comment"]` for the
/// persisted `.ryopack` fixture (`tests/fixtures/load/persisted`).
#[derive(Debug, Default)]
pub(crate) struct SampleWalk;

/// Minimal reader paired with [`SampleWalk`].
#[derive(Debug, Default)]
pub(crate) struct SampleWalkReader;

/// Minimal visit session paired with [`SampleWalkReader`].
pub(crate) struct SampleWalkSession<'a, C>(PhantomData<(&'a mut SampleWalkReader, &'a mut C)>);

impl<'a, C> From<(&'a mut SampleWalkReader, &'a mut C)> for SampleWalkSession<'a, C> {
    fn from(_: (&'a mut SampleWalkReader, &'a mut C)) -> Self {
        Self(PhantomData)
    }
}

impl<C: NumberedConsumerServicePort> VisitServicePort for SampleWalkSession<'_, C> {
    fn visit(&mut self, _visit: VisitRequest<'_>, _symbols: &mut Symbols) -> Result<(), WalkError> {
        Ok(())
    }
}

impl NumberedReaderServicePort for SampleWalkReader {
    type Session<'a, C>
        = SampleWalkSession<'a, C>
    where
        Self: 'a,
        C: NumberedConsumerServicePort + 'a;

    fn release_tree(&mut self) {}
}

impl WalkEngineServicePort for SampleWalk {
    type Reader<'a>
        = SampleWalkReader
    where
        Self: 'a;

    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities::default()
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("sample")
    }
    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::SyntaxTree {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }
    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn kind_count(&self) -> Count {
        Count::from(2_usize)
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn open(&self) -> Self::Reader<'_> {
        SampleWalkReader
    }
    fn fill_demand(&self, _: Relation) -> FillDemand {
        FillDemand::Unwanted
    }
    fn node_id_demand(&self) -> TokenDemand {
        TokenDemand::NodesOnly
    }
    fn projections(&self) -> &'static [Relation] {
        &[Relation::SyntaxTree]
    }
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref().ends_with(".sample") {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
    fn render_support(&self) -> RenderSupport {
        RenderSupport::Unsupported
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }
    fn spells(&self, _kind: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            node_kinds: 0_usize.into(),
            kinds: WalkKinds(vec![NameText::from("entry"), NameText::from("comment")]),
            fields: FieldNames(Vec::new()),
            fixed: FixedNames(Vec::new()),
        }
    }
}

/// Minimal linked-project stub for [`SampleLanguage`].
#[derive(Debug, Default)]
pub(crate) struct SampleLinkedProject;

impl LinkedServicePort for SampleLinkedProject {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }
    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }
    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }
    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Language port matching the persisted `.ryopack` fixture's `"sample"` language vocabulary.
pub(crate) struct SampleLanguage<I> {
    /// Single `"sample"` language connection.
    connections: Vec<LanguageConnection<SampleWalk, SampleLinkedProject>>,
    /// Measurement kit type witness.
    instruments: PhantomData<I>,
}

impl<I: Instruments> SampleLanguage<I> {
    /// Builds the `"sample"` language port supplying `SyntaxTree` with kinds `entry` and `comment`.
    pub(crate) fn new() -> Self {
        let connection = language_connection::factory::new(SampleWalk, SampleLinkedProject, Off)
            .connect(
                LanguageName::from("sample".to_owned()),
                LanguageBuild::from("sample-v1".to_owned()),
            );
        Self {
            connections: vec![connection],
            instruments: PhantomData,
        }
    }
}

impl<I: Instruments> LanguagePortServicePort for SampleLanguage<I> {
    type Walk = SampleWalk;
    type Project = SampleLinkedProject;
    type Instruments = I;

    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
        &self.connections
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(vec![KindVocabulary {
            language: LanguageName::from("sample".to_owned()),
            kinds: vec![
                KindWord::from("entry".to_owned()),
                KindWord::from("comment".to_owned()),
            ],
            fields: Vec::new(),
            fixed: Vec::new(),
        }])
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(vec![LinkedName::from("sample".to_owned())])
    }

    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }

    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }

    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
    }
}

/// Builds a unified [`QueryUseCase`] via `ryo_query::factory::new` backed by [`EmptyLanguage`].
pub(crate) fn build_replay_use_case<Ld, I>(
    load: Ld,
    config: QueryConfig,
    observed: Option<Arc<Mutex<Vec<ObservedFile>>>>,
    kit: I,
) -> (impl QueryUseCase, Arc<AtomicUsize>)
where
    Ld: LoadServicePort + Send + Sync,
    I: Instruments,
{
    build_replay_use_case_with_language(
        load,
        EmptyLanguage(kit.clone()),
        EmptyLanguage(kit.clone()),
        config,
        observed,
        kit,
    )
}

/// Builds the replay [`ReplayOpeners`] collaborator bound to `kit`.
fn openers<I>(kit: I) -> ReplayOpeners<I>
where
    I: Instruments,
{
    ReplayOpeners(kit)
}

/// Builds a unified [`QueryUseCase`] via `ryo_query::factory::new` with custom scan counters.
pub(crate) fn build_replay_use_case_with_counters<Ld, I>(
    load: Ld,
    config: QueryConfig,
    counters: ReplayCounters,
    kit: I,
) -> (impl QueryUseCase, Arc<AtomicUsize>)
where
    Ld: LoadServicePort + Send + Sync,
    I: Instruments,
{
    build_replay_use_case_inner(
        load,
        (EmptyLanguage(kit.clone()), EmptyLanguage(kit.clone())),
        snapshots::program_snapshots(kit.clone()),
        config,
        None,
        counters,
        kit,
    )
}

/// Builds a unified [`QueryUseCase`] via `ryo_query::factory::new` with caller-selected language
/// ports.
pub(crate) fn build_replay_use_case_with_language<Ld, LangPop, LangWire, I>(
    load: Ld,
    population_language: LangPop,
    wiring_language: LangWire,
    config: QueryConfig,
    observed: Option<Arc<Mutex<Vec<ObservedFile>>>>,
    kit: I,
) -> (impl QueryUseCase, Arc<AtomicUsize>)
where
    Ld: LoadServicePort + Send + Sync,
    LangPop: LanguagePortServicePort<Instruments = I> + 'static,
    LangWire: LanguagePortServicePort<Instruments = I>,
    I: Instruments,
{
    build_replay_use_case_inner(
        load,
        (population_language, wiring_language),
        snapshots::program_snapshots(kit.clone()),
        config,
        observed,
        ReplayCounters::default(),
        kit,
    )
}

/// Builds a unified [`QueryUseCase`] via `ryo_query::factory::new` with caller-selected language
/// ports and program snapshot service.
pub(crate) fn build_replay_use_case_with_snapshots<Ld, LangPop, LangWire, Snap, I>(
    load: Ld,
    languages: (LangPop, LangWire),
    snapshots_svc: Snap,
    config: QueryConfig,
    observed: Option<Arc<Mutex<Vec<ObservedFile>>>>,
    kit: I,
) -> (impl QueryUseCase, Arc<AtomicUsize>)
where
    Ld: LoadServicePort + Send + Sync,
    LangPop: LanguagePortServicePort<Instruments = I> + 'static,
    LangWire: LanguagePortServicePort<Instruments = I>,
    Snap: ProgramSnapshotServicePort<Instruments = I> + Clone + Send + Sync,
    I: Instruments,
{
    build_replay_use_case_inner(
        load,
        languages,
        snapshots_svc,
        config,
        observed,
        ReplayCounters::default(),
        kit,
    )
}

/// Internal builder assembling [`QueryWiring`] and calling `ryo_query::factory::new`.
fn build_replay_use_case_inner<Ld, LangPop, LangWire, Snap, I>(
    load: Ld,
    (population_language, wiring_language): (LangPop, LangWire),
    snapshots_svc: Snap,
    config: QueryConfig,
    observed: Option<Arc<Mutex<Vec<ObservedFile>>>>,
    counters: ReplayCounters,
    kit: I,
) -> (impl QueryUseCase, Arc<AtomicUsize>)
where
    Ld: LoadServicePort + Send + Sync,
    LangPop: LanguagePortServicePort<Instruments = I> + 'static,
    LangWire: LanguagePortServicePort<Instruments = I>,
    Snap: ProgramSnapshotServicePort<Instruments = I> + Clone + Send + Sync,
    I: Instruments,
{
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let words = catalog::dictionaries(kit.clone());
    let cf = cross_file_parts::cross_file_wiring(
        Arc::new(Store),
        Arc::new(population_language),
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
    let lend = ReplayFileLend {
        scans: Arc::clone(&scans),
        observed,
        counters,
        instruments: kit.clone(),
    };
    let wiring = QueryWiring {
        files: QueryFiles {
            workers: QueryWorkersSetup {
                visit: visit_svc,
                lend,
            },
            sources: QuerySources {
                openers: openers(kit.clone()),
                population: cf.population,
            },
        },
        programs: QueryPrograms {
            languages: QueryLanguages {
                dictionaries: words,
                language: wiring_language,
            },
            packs: QueryPacks {
                load,
                snapshots: snapshots_svc,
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
    let use_case = ryo_query::factory::new(
        wiring,
        cross_file,
        evaluate,
        config,
        RefusalSelection::from(UnspannedRefusal),
        QueryHeadingsSelection::from(EmptyHeadings),
        kit,
    );
    (use_case, scans)
}
