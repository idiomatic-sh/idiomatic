//! Public SDK validation types, wire schemas, and `Validator` handle.

use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::PointName;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::run::types::StepCount;
use ryo_relations::description::types::{HostedRelation, RelationName};
use ryo_ryoql::check::types::{BoundObservationInput, NamedRelationSchema};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::{
    QueryModuleCatalog as CoreQueryModuleCatalog, QueryModuleSource as CoreQueryModuleSource,
    RyoQlQuery as CoreRyoQlQuery,
};
use ryo_validate::inbound::use_cases::validate::types::{
    ValidateReport as CoreValidateReport, ValidateRequest as CoreValidateRequest,
};

/// Named source bytes of a checked RyoQL module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryModuleSource(pub(crate) CoreQueryModuleSource);

impl From<CoreQueryModuleSource> for QueryModuleSource {
    fn from(inner: CoreQueryModuleSource) -> Self {
        Self(inner)
    }
}

impl From<QueryModuleSource> for CoreQueryModuleSource {
    fn from(source: QueryModuleSource) -> Self {
        source.0
    }
}

/// Immutable module set shared across roots.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryModuleCatalog(pub(crate) CoreQueryModuleCatalog);

impl From<CoreQueryModuleCatalog> for QueryModuleCatalog {
    fn from(inner: CoreQueryModuleCatalog) -> Self {
        Self(inner)
    }
}

impl From<QueryModuleCatalog> for CoreQueryModuleCatalog {
    fn from(catalog: QueryModuleCatalog) -> Self {
        catalog.0
    }
}

/// A nonblank RyoQL root query paired with its validated, shared module catalog.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RyoQlQuery(pub(crate) CoreRyoQlQuery);

impl RyoQlQuery {
    /// Returns the raw UTF-8 view of the root query document.
    #[must_use = "inspect the root query text"]
    pub fn root_text(&self) -> QueryView<'_> {
        QueryView::from(&self.0)
    }
}

impl From<CoreRyoQlQuery> for RyoQlQuery {
    fn from(inner: CoreRyoQlQuery) -> Self {
        Self(inner)
    }
}

impl From<RyoQlQuery> for CoreRyoQlQuery {
    fn from(query: RyoQlQuery) -> Self {
        query.0
    }
}

/// Wire text wrapper parsed into a validated [`RyoQlQuery`] via `TryFrom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryTextSchema(pub String);

impl From<String> for QueryTextSchema {
    fn from(text: String) -> Self {
        Self(text)
    }
}

impl From<&str> for QueryTextSchema {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

/// Unchecked named module source parsed into [`QueryModuleSource`] via `TryFrom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryModuleSchema<'a> {
    /// Module identifier used in `import` statements and diagnostics.
    pub id: QueryView<'a>,
    /// Unmodified UTF-8 module body.
    pub text: QueryView<'a>,
}

/// Unchecked module sequence indexed into [`QueryModuleCatalog`] via `TryFrom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryCatalogSchema(pub Vec<QueryModuleSource>);

impl From<Vec<QueryModuleSource>> for QueryCatalogSchema {
    fn from(sources: Vec<QueryModuleSource>) -> Self {
        Self(sources)
    }
}

/// Unchecked root document paired with an immutable [`QueryModuleCatalog`], parsed into
/// [`RyoQlQuery`] via `TryFrom`.
#[derive(Clone, Copy, Debug)]
pub struct QueryBundleSchema<'a> {
    /// Logical identifier of the root query.
    pub id: QueryView<'a>,
    /// Original root query bytes.
    pub text: QueryView<'a>,
    /// Shared module catalog.
    pub catalog: &'a QueryModuleCatalog,
}

/// One query to validate, as the caller writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidateRequest {
    /// The bound observations the query reads; empty when it reads none.
    pub observations: Vec<BoundObservationInput>,
    /// The query text: its root and modules.
    pub text: RyoQlQuery,
    /// The host's relations the query may read.
    pub hosted: Vec<HostedRelation>,
    /// Explicit language-owned schemas, independent of linked kind vocabularies.
    pub named: Vec<NamedRelationSchema>,
}

impl From<ValidateRequest> for CoreValidateRequest {
    fn from(request: ValidateRequest) -> Self {
        Self {
            observations: request.observations,
            text: request.text.into(),
            hosted: request.hosted,
            named: request.named,
        }
    }
}

impl From<CoreValidateRequest> for ValidateRequest {
    fn from(request: CoreValidateRequest) -> Self {
        Self {
            observations: request.observations,
            text: request.text.into(),
            hosted: request.hosted,
            named: request.named,
        }
    }
}

/// What a valid query uses, for the caller to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidateReport {
    /// The catalog and language-named reads, each once, in first use order.
    pub relations: Vec<RelationName>,
    /// The operators the query writes, each once, in first use order.
    pub operators: Vec<OperatorName>,
    /// The typed or runnable step count.
    pub steps: StepCount,
}

impl From<CoreValidateReport> for ValidateReport {
    fn from(report: CoreValidateReport) -> Self {
        Self {
            relations: report.relations,
            operators: report.operators,
            steps: report.steps,
        }
    }
}

impl From<ValidateReport> for CoreValidateReport {
    fn from(report: ValidateReport) -> Self {
        Self {
            relations: report.relations,
            operators: report.operators,
            steps: report.steps,
        }
    }
}

/// Composed RyoQL query validator wired once at construction and safe to share across threads.
///
/// ```
/// use ryo::query::{LanguageRegistrations, RyoQlQuery, ValidateRequest, Validator};
///
/// let validator = Validator::new(LanguageRegistrations::instrumented(instrumentation::Off));
/// let query = RyoQlQuery::try_from(
///     "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
/// )
/// .expect("valid RyoQL");
/// let report = validator
///     .validate(ValidateRequest {
///         text: query,
///         hosted: Vec::new(),
///         observations: Vec::new(),
///         named: Vec::new(),
///     })
///     .expect("query validates");
/// assert!(u64::from(report.steps) >= 1);
/// ```
pub struct Validator<U> {
    /// Composed validation use case built once in `new` or `instrumented`.
    pub(crate) inner: U,
}

impl<U> Debug for Validator<U> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Validator))
            .finish_non_exhaustive()
    }
}

/// Measurement vocabulary for the SDK validator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ValidationPoint {
    /// One checked request forwarded to the workflow.
    Dispatch,
}

impl From<ValidationPoint> for PointName {
    fn from(point: ValidationPoint) -> Self {
        match point {
            ValidationPoint::Dispatch => {
                const { instrumentation::point_literal(super::constants::DISPATCH) }
            }
        }
    }
}
