//! Static syntax environment (`SdkSyntaxEnv`) and zero-erasure
//! shared wrappers for SDK query composition.
use core::marker::PhantomData;
use ryo_engine::{
    AbsentWord, ClosedPopulations, CrossFileAnswers, CrossFileError, CrossFileRun,
    CrossFileServicePort, CrossFileSink, CrossFileSource, Handover, Handovers, ProjectInputs,
    ProjectPopulation, ScreenFile, ScreenRequirements, ScreenScratch, ScreenServicePort,
    ScreenTarget, Screens, TransferVocabulary, Verdict,
};
use ryo_language::{
    Dictionary, FilePath, FileProject, FrozenDictionary, LanguageConnection, LanguageError,
    LanguagePort, LinkedNames, ManifestReading, ProjectAnswer, ProjectEntries, ProjectFileRows,
    ProjectToRead, Symbols, UnknownReasons,
};
use ryo_operators::{LogicalProgram, RuleOrdinal};
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::{
    BindingNumber, JudgedQuery, LowerRequest, Plan, StepNodes, WorkerRule,
};
use ryo_programs::{BoundPrograms, LoadedRules, Programs};
use ryo_query::outbound::load::types::LoadGroups;
use ryo_query::outbound::path_globs::types::{Glob, GlobPathOrdinal, SortedPaths};
use ryo_query::{
    LoadOutboundPort, PathGlobsError, PathGlobsOutboundPort, Refusal, RefusalOutboundPort,
    RoundTally, SessionReportOutboundPort,
};
use ryo_relations::description::types::{HostedRelation, KindVocabularies};
use ryo_ryoql::ryo_ql_syntax::errors::SyntaxError;
use ryo_ryoql::ryo_ql_syntax::interface::Syntax;
use ryo_ryoql::ryo_ql_syntax::types::{
    FragmentProgram, ParsedQueryBundle, QuerySourceId, QueryView, RyoQlQuery, WrittenProgram,
};
use ryo_ryoql::{
    Attribution, Check, CheckError, CheckedQuery, ParsedModules, QueryRequest as RyoQlCheckRequest,
    QuerySummary,
};
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use std::sync::Arc;

/// Static zero-erasure `Arc` wrapper sharing one constructed [`Syntax`] service across parse and
/// check collaborators without duplicate construction.
#[derive(Debug)]
pub(crate) struct SharedSyntax<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedSyntax<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Syntax> Syntax for SharedSyntax<T> {
    fn read(&self, text: QueryView<'_>) -> Result<WrittenProgram, SyntaxError> {
        self.0.read(text)
    }

    fn read_bundle(&self, bundle: &RyoQlQuery) -> Result<ParsedQueryBundle, SyntaxError> {
        self.0.read_bundle(bundle)
    }

    fn read_fragment(
        &self,
        source_id: &QuerySourceId,
        text: QueryView<'_>,
    ) -> Result<FragmentProgram, SyntaxError> {
        self.0.read_fragment(source_id, text)
    }

    fn read_root(&self, bundle: &RyoQlQuery) -> Result<WrittenProgram, SyntaxError> {
        self.0.read_root(bundle)
    }
}

/// Static zero-erasure `Arc` wrapper sharing one constructed [`Check`] service across validation
/// and headings resolution.
#[derive(Debug)]
pub(crate) struct SharedCheck<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedCheck<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Check> Check for SharedCheck<T> {
    fn check(&self, request: RyoQlCheckRequest) -> Result<CheckedQuery, CheckError> {
        self.0.check(request)
    }

    fn check_parsed(
        &self,
        request: RyoQlCheckRequest,
        modules: &ParsedModules,
    ) -> Result<CheckedQuery, CheckError> {
        self.0.check_parsed(request, modules)
    }

    fn locate(&self, query: &CheckedQuery, word: QueryView<'_>) -> Attribution {
        self.0.locate(query, word)
    }

    fn summary(&self, query: &CheckedQuery) -> QuerySummary {
        self.0.summary(query)
    }
}

/// Static zero-erasure `Arc` wrapper sharing one constructed [`LowerServicePort`] service across loading,
/// binding, validation, and headings resolution.
#[derive(Debug)]
pub(crate) struct SharedLower<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedLower<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LowerServicePort> LowerServicePort for SharedLower<T> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        self.0.lower(request)
    }

    fn logical<R>(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&LogicalProgram<'_>, StepNodes) -> R,
    ) -> R {
        self.0.logical(plan, rules, then)
    }

    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.0.judge(query, kinds)
    }
}

/// The SDK selects this grammar for program loading and checking.
#[derive(Debug)]
pub(crate) struct SdkSyntaxEnv<K>(PhantomData<K>);

/// Shared SDK choices for syntax, relation and operator catalogs, and measurements.
#[derive(Debug)]
pub(crate) struct SdkCheckEnv<K>(PhantomData<K>);

/// Static zero-erasure `Arc` wrapper sharing one constructed [`ScreenServicePort`] service across
/// `ScreeningPassService` and `ScanService::prepare_screens`.
#[derive(Debug)]
pub(crate) struct SharedScreen<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedScreen<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: ScreenServicePort> ScreenServicePort for SharedScreen<T> {
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut Dictionary,
    ) -> Screens {
        self.0
            .prepare_screens(programs, requirements, bound, admitted, target, words)
    }

    fn contents<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        self.0.contents(screens, bindings, file, scratch, verdicts);
    }

    fn checks<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        self.0.checks(screens, bindings, file, scratch, verdicts);
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`CrossFileServicePort`].
#[derive(Debug)]
pub(crate) struct SharedCrossFile<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedCrossFile<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: CrossFileServicePort> CrossFileServicePort for SharedCrossFile<T> {
    type Store = T::Store;
    type Stores = T::Stores;
    type Host = T::Host;
    type Instruments = T::Instruments;
    type Symbols = T::Symbols;
    type Projector = T::Projector;
    type Dictionaries = T::Dictionaries;

    fn project_population<O>(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<
        Self::Stores,
        Self::Instruments,
        Self::Symbols,
        Self::Projector,
        Self::Dictionaries,
    >
    where
        O: FileProject,
    {
        self.0.project_population(programs, selected, inputs)
    }

    fn handover(
        &self,
        prefix: &FrozenDictionary,
        absent: AbsentWord,
        vocabularies: &[TransferVocabulary<'_>],
    ) -> Handover<Self::Store> {
        self.0.handover(prefix, absent, vocabularies)
    }

    fn file<'a>(
        &'a self,
        handover: &'a mut Handover<Self::Store>,
    ) -> impl CrossFileSink<Self::Store, Self::Instruments> + 'a {
        self.0.file(handover)
    }

    fn receive(&self, handover: &mut Handover<Self::Store>) {
        self.0.receive(handover);
    }

    fn cross_file<O>(
        &self,
        run: CrossFileRun<'_, Self::Host, O>,
        handed: Handovers<Self::Store>,
        retained: &mut ClosedPopulations<<Self::Store as PackTables>::Packed>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject + CrossFileSource,
    {
        self.0.cross_file(run, handed, retained)
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`LanguagePort`].
#[derive(Debug)]
pub(crate) struct SharedLanguage<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedLanguage<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LanguagePort> LanguagePort for SharedLanguage<T> {
    type Instruments = T::Instruments;
    fn connections(&self) -> &[LanguageConnection] {
        self.0.connections()
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        self.0.kind_vocabularies()
    }

    fn linked(&self) -> LinkedNames {
        self.0.linked()
    }

    fn project(
        &self,
        project: &ProjectToRead<'_>,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        self.0.project(project, symbols, rows)
    }

    fn project_entries(&self, project: &ProjectToRead<'_>) -> ProjectEntries {
        self.0.project_entries(project)
    }

    fn reads_manifest(&self, path: &FilePath) -> ManifestReading {
        self.0.reads_manifest(path)
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        self.0.unknown_reasons()
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`LoadOutboundPort`].
#[derive(Debug)]
pub(crate) struct SharedLoad<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedLoad<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LoadOutboundPort> LoadOutboundPort for SharedLoad<T> {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        self.0.load(groups)
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`PathGlobsOutboundPort`].
#[derive(Debug)]
pub(crate) struct SharedPathGlobs<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedPathGlobs<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: PathGlobsOutboundPort> PathGlobsOutboundPort for SharedPathGlobs<T> {
    type Compiled = T::Compiled;

    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError> {
        self.0.compile(globs)
    }

    fn parse(&self, glob: &Glob) -> Result<(), PathGlobsError> {
        self.0.parse(glob)
    }

    fn select(
        &self,
        paths: &SortedPaths,
        includes: &[&Self::Compiled],
        exclude: &Self::Compiled,
        out: &mut Vec<GlobPathOrdinal>,
    ) {
        self.0.select(paths, includes, exclude, out);
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`SessionReportOutboundPort`].
#[derive(Debug)]
pub(crate) struct SharedSessionReport<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedSessionReport<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: SessionReportOutboundPort> SessionReportOutboundPort for SharedSessionReport<T> {
    fn round(&self, tally: &RoundTally) {
        self.0.round(tally);
    }
}

/// Static zero-erasure `Arc` forwarding wrapper for [`RefusalOutboundPort`].
#[derive(Debug)]
pub(crate) struct SharedRefusal<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedRefusal<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: RefusalOutboundPort> RefusalOutboundPort for SharedRefusal<T> {
    fn refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        self.0.refusal(query, hosted)
    }
}
