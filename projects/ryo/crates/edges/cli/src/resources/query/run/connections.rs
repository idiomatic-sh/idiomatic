//! Connection wrappers, static language reader openers, and refusal/headings adapters
//! for `query run`.
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_engine::missing::interface::MissingServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{FilePath, ProjectEntries, RootPath, ToolMessage};
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::vocabulary::types::{LinkedNames, UnknownReasons};
use ryo_language::connection::types::LanguageConnection;
use ryo_operators::kernel_prepare::interface::{
    KernelPrepareServicePort, OperatorShapeServicePort,
};
use ryo_operators::kernel_prepare::types::{CompileScopeId, PreparedStep};
use ryo_operators::kernels::concepts::recipe_binding::interface::RecipeBindingServicePort;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::{LogicalProgram, PreparedProgram};
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::{
    JudgedQuery, LogicalInputs, LowerRequest, Plan, PreparedLogical, WorkerRule,
};
use ryo_query::inbound::use_cases::query::types::{QueryDiagnostic, RefusalAttribution};
use ryo_relations::description::types::{HostedRelation, KindVocabularies};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::{
    CheckedQuery, NamedRelationSchema, QueryRequest as RyoQlCheckRequest, QuerySummary,
    RefusedQuery,
};
use ryo_ryoql::parse::types::ParsedModules;
use ryo_ryoql::program::types::{FragmentProgram, ParsedQueryBundle, WrittenProgram};
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QueryOrigin, QuerySourceId, QuerySpan, QueryView, RefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::errors::SyntaxError;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, ColumnName};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::ValidateRequest;
use std::fs::File;
use std::path::{Component, Path};
use std::sync::Arc;

#[cfg(test)]
#[path = "connections_test.rs"]
mod tests;

/// Root document identifier assigned to standalone RyoQL queries.
const ROOT_SOURCE_ID: &str = "<query>";

/// Zero-erasure `Arc` wrapper sharing one [`RyoQlSyntaxServicePort`] across parse and check collaborators.
#[derive(Debug)]
pub(crate) struct SharedSyntaxService<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedSyntaxService<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: RyoQlSyntaxServicePort> RyoQlSyntaxServicePort for SharedSyntaxService<T> {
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

/// Zero-erasure `Arc` wrapper sharing one [`CheckServicePort`] across validation and headings.
#[derive(Debug)]
pub(crate) struct SharedCheckService<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedCheckService<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: CheckServicePort> CheckServicePort for SharedCheckService<T> {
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

/// Zero-erasure `Arc` wrapper sharing one [`LowerServicePort`] across load, bind, validate, and headings.
#[derive(Debug)]
pub(crate) struct SharedLowerService<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedLowerService<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LowerServicePort> LowerServicePort for SharedLowerService<T> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        self.0.lower(request)
    }

    fn logical<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p> {
        self.0.logical(plan, rules)
    }

    fn program<'a>(&self, inputs: &'a LogicalInputs<'a>) -> LogicalProgram<'a> {
        self.0.program(inputs)
    }

    fn judge(
        &self,
        query: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.0.judge(query, kinds)
    }
}

/// Zero-erasure `Arc` wrapper sharing one [`LanguagePortServicePort`] across query, cross-file, and validate.
#[derive(Debug)]
pub(crate) struct SharedLanguageService<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedLanguageService<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: LanguagePortServicePort> LanguagePortServicePort for SharedLanguageService<T> {
    type Walk = T::Walk;
    type Project = T::Project;
    type Instruments = T::Instruments;

    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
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

/// Root-accurate [`MissingServicePort`] reporting the filesystem open error for missing closed-project files.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CliMissingContributionService;

impl MissingServicePort for CliMissingContributionService {
    fn missing_contribution(&self, root: &RootPath, path: &FilePath) -> ToolMessage {
        let relative = Path::new(path.as_ref());
        for component in relative.components() {
            match component {
                Component::Normal(_) | Component::CurDir => {}
                Component::Prefix(_) | Component::RootDir | Component::ParentDir => {
                    return ToolMessage::from("path escapes repository root".to_owned());
                }
            }
        }
        let full = Path::new(root.as_ref()).join(relative);
        match File::open(full) {
            Ok(_) => ToolMessage::from("cannot read the file".to_owned()),
            Err(error) => ToolMessage::from(error.to_string()),
        }
    }
}

/// Whether a diagnostic's [`QueryOrigin`] points to the root query or an external module/trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OriginScope {
    /// Diagnostic originates directly in the root query with an empty trace.
    Root,
    /// Diagnostic originates in an imported module or carries a non-empty trace.
    External,
}

/// Classifies `origin` as [`OriginScope::Root`] or [`OriginScope::External`].
fn origin_scope(origin: &QueryOrigin) -> OriginScope {
    if origin.source_id.as_ref() != ROOT_SOURCE_ID || !origin.trace.as_ref().is_empty() {
        OriginScope::External
    } else {
        OriginScope::Root
    }
}

/// Attributes refused queries to source spans over any [`ValidateUseCase`], preserving external
/// module/trace origins.
#[derive(Debug)]
pub(crate) struct CliRefusal<V> {
    /// Validator asked when rule lowering refuses a query.
    validator: V,
}

impl<V> CliRefusal<V> {
    /// Wraps `validator` as a refusal explainer.
    #[must_use = "pass CliRefusal into RefusalSelection::Custom"]
    pub(crate) const fn new(validator: V) -> Self {
        Self { validator }
    }
}

impl<V: ValidateUseCase> CliRefusal<V> {
    /// Explains why `query` was refused, attributing source spans whenever validation fails.
    #[must_use = "return RefusalAttribution from RefusalSelection::Custom"]
    pub(crate) fn explain(
        &self,
        query: &RyoQlQuery,
        hosted: &[HostedRelation],
    ) -> RefusalAttribution {
        let root_len = <&str>::from(QueryView::from(query)).len();
        let whole = QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(root_len),
        };
        let request = ValidateRequest {
            text: query.clone(),
            hosted: hosted.to_vec(),
            observations: Vec::new(),
            named: Vec::new(),
        };
        match self.validator.validate(request) {
            Ok(_) => RefusalAttribution::Unspanned,
            Err(ValidateError::Refused { error }) => RefusalAttribution::Spanned(error),
            Err(ValidateError::Uncompilable { error }) => {
                let rendered = error.to_string();
                let diagnostic = match error.origin {
                    Attribution::Located(origin)
                        if origin_scope(&origin) == OriginScope::External =>
                    {
                        let invalid = CheckError::Invalid {
                            span: error.span,
                            message: error.message,
                        };
                        CheckError::Located {
                            origin,
                            error: Box::new(invalid),
                        }
                    }
                    Attribution::Located(_) | Attribution::Unlocated => CheckError::Invalid {
                        span: whole,
                        message: RefusalMessage::from(rendered),
                    },
                };
                RefusalAttribution::Spanned(RefusedQuery::from(diagnostic))
            }
            Err(ValidateError::UnknownKind {
                reason,
                origin,
                span,
            }) => {
                let invalid = CheckError::Invalid {
                    span,
                    message: reason,
                };
                let diagnostic = match origin {
                    Attribution::Located(origin)
                        if origin_scope(&origin) == OriginScope::External =>
                    {
                        CheckError::Located {
                            origin,
                            error: Box::new(invalid),
                        }
                    }
                    Attribution::Located(_) | Attribution::Unlocated => invalid,
                };
                RefusalAttribution::Spanned(RefusedQuery::from(diagnostic))
            }
        }
    }
}

/// Independent headings preflight resolver supplied to `QueryHeadingsSelection::Custom`.
pub(crate) struct CliHeadings<C, L> {
    /// Shared RyoQL checker.
    pub(crate) check: C,
    /// Shared plan lowerer/judge.
    pub(crate) lower: L,
    /// Pre-computed named relation schemas across linked languages.
    pub(crate) named: Vec<NamedRelationSchema>,
    /// Pre-computed kind vocabularies across linked languages.
    pub(crate) kinds: KindVocabularies,
}

impl<C, L> Debug for CliHeadings<C, L> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CliHeadings))
            .finish_non_exhaustive()
    }
}

impl<C, L> CliHeadings<C, L>
where
    C: CheckServicePort,
    L: LowerServicePort,
{
    /// Resolves projected output column headings for `query` without executing the pipeline.
    ///
    /// # Errors
    ///
    /// Returns [`QueryDiagnostic`] when `query` is blank, fails RyoQL checking, or fails plan judging.
    pub(crate) fn resolve(&self, query: &RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> {
        let root_text: &str = QueryView::from(query).into();
        if root_text.trim().is_empty() {
            return Err(QueryDiagnostic::from("query text is blank"));
        }
        let checked = self
            .check
            .check(RyoQlCheckRequest {
                text: query.clone(),
                hosted: Vec::new(),
                observations: Vec::new(),
                named: self.named.clone(),
            })
            .map_err(|error| QueryDiagnostic::from(RefusedQuery::from(error).to_string()))?;
        let judged = self
            .lower
            .judge(&checked, &self.kinds)
            .map_err(|error| match error {
                PlanError::Refused(check_error) => {
                    QueryDiagnostic::from(RefusedQuery::from(check_error).to_string())
                }
                other @ (PlanError::Admission { .. }
                | PlanError::MissingEmit
                | PlanError::UnknownKind(_)
                | PlanError::Unplanned(_)
                | PlanError::UnplannedPack(_)) => QueryDiagnostic::from(other.to_string()),
            })?;
        Ok(judged
            .headings
            .into_iter()
            .map(|col| ColumnName::from(col.as_ref().to_owned()))
            .collect())
    }
}

/// Adapter bridging [`RecipeBindingServicePort`] to operator preparation ports.
#[derive(Clone)]
pub(crate) struct RecipesService<R>(pub(crate) R);

impl<R> OperatorShapeServicePort<OperatorCall> for RecipesService<R>
where
    R: RecipeBindingServicePort,
{
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.0.shape_of(call, inputs)
    }
}

impl<R> KernelPrepareServicePort for RecipesService<R>
where
    R: RecipeBindingServicePort,
{
    fn begin_compile_scope(&self) -> CompileScopeId {
        self.0.begin_compile_scope()
    }

    fn end_compile_scope(&self, scope: CompileScopeId) {
        self.0.end_compile_scope(scope);
    }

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
