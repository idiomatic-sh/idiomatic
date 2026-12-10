//! Shared static environments (`SdkSyntaxEnv`, `SdkCheckEnv`, `SdkLowerEnv`) and panic-safe
//! [`Measured`] instrumentation wrapper for SDK query composition.

use core::marker::PhantomData;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, PointName, count_literal, point_literal,
};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{JudgedQuery, Lower, LowerRequest, Plan, PlanError, StepNodes, WorkerRule};
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::{QueryError, QueryReport, QueryRequest};
use ryo_relations::{CatalogService, DescriptionService, KindVocabularies, TermsService};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::syntax::errors::SyntaxError;
use ryo_ryoql::syntax::interface::Syntax;
use ryo_ryoql::syntax::service::SyntaxEnv;
use ryo_ryoql::syntax::types::{
    FragmentProgram, ParsedQueryBundle, QuerySourceId, QueryView, RyoQlQuery, WrittenProgram,
};
use ryo_ryoql::{
    Attribution, Check, CheckError, CheckedQuery, ParsedModules, QueryRequest as RyoQlCheckRequest,
    QuerySummary, SyntaxService,
};
use std::sync::Arc;

/// Measuring points emitted by the SDK composition edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SdkPoint {
    /// Constructing a [`crate::resources::query::run::types::Linter`].
    LinterNew,
    /// Executing one non-empty [`crate::resources::query::run::types::Linter::lint`] round.
    LinterLint,
}

impl From<SdkPoint> for PointName {
    fn from(point: SdkPoint) -> Self {
        match point {
            SdkPoint::LinterNew => const { point_literal(b"sdk.linter.new") },
            SdkPoint::LinterLint => const { point_literal(b"sdk.linter.lint") },
        }
    }
}

/// Count names emitted when leaving [`SdkPoint::LinterLint`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SdkCount {
    /// Number of requests entering `Linter::lint`.
    RowsIn,
    /// Number of reports or refusals leaving `Linter::lint`.
    RowsOut,
}

impl From<SdkCount> for CountName {
    fn from(count: SdkCount) -> Self {
        match count {
            SdkCount::RowsIn => const { count_literal(b"rows_in") },
            SdkCount::RowsOut => const { count_literal(b"rows_out") },
        }
    }
}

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

/// Static zero-erasure `Arc` wrapper sharing one constructed [`Lower`] service across loading,
/// binding, validation, and headings resolution.
#[derive(Debug)]
pub(crate) struct SharedLower<T>(pub(crate) Arc<T>);

impl<T> Clone for SharedLower<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Lower> Lower for SharedLower<T> {
    fn lower(&self, request: LowerRequest<'_>) -> Plan {
        self.0.lower(request)
    }

    fn logical<R>(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        then: impl FnOnce(&ryo_operators::LogicalProgram<'_>, StepNodes) -> R,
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

/// Static [`SyntaxEnv`] binding the SDK's injected measurement kit `K`.
#[derive(Debug)]
pub(crate) struct SdkSyntaxEnv<K>(PhantomData<K>);

impl<K: Instruments> SyntaxEnv for SdkSyntaxEnv<K> {
    type Instruments = K;
}

/// Static [`CheckEnv`] binding shared syntax, relation catalog, operator catalog, and kit `K`.
#[derive(Debug)]
pub(crate) struct SdkCheckEnv<K>(PhantomData<K>);

impl<K: Instruments> CheckEnv for SdkCheckEnv<K> {
    type Syntax = SharedSyntax<SyntaxService<SdkSyntaxEnv<K>>>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<K>;
    type Instruments = K;
}

/// Static [`LowerEnv`] binding plan lowering collaborators and kit `K`.
#[derive(Debug)]
pub(crate) struct SdkLowerEnv<K>(PhantomData<K>);

impl<K: Instruments> LowerEnv for SdkLowerEnv<K> {
    type Compare = CompareService<K>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<K>;
    type Passes = PassesService<K>;
    type Partition = PartitionService<K>;
    type Instruments = K;
}

/// Drop guard guaranteeing `Instruments::leave` runs even if the wrapped query panics.
struct LintLeaveGuard<'a, K: Instruments> {
    /// Measuring kit owning the entered span.
    kit: &'a K,
    /// Active start token, taken once when leaving.
    start: Option<K::Start>,
    /// Input request count.
    rows_in: u64,
    /// Output answer count (0 if unwinding due to a panic).
    rows_out: u64,
}

impl<K: Instruments> Drop for LintLeaveGuard<'_, K> {
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            self.kit.leave(
                start,
                &[
                    MeasurementCount {
                        name: CountName::from(SdkCount::RowsIn),
                        value: CountAmount::from(self.rows_in),
                    },
                    MeasurementCount {
                        name: CountName::from(SdkCount::RowsOut),
                        value: CountAmount::from(self.rows_out),
                    },
                ],
            );
        }
    }
}

/// Measuring wrapper implementing [`QueryUseCase`] for `Linter`: skips empty batches immediately
/// and records `sdk.linter.lint` with `rows_in` and `rows_out` counts for every non-empty round.
#[derive(Debug)]
pub(crate) struct Measured<U, K> {
    /// Inner query use case receiving each non-empty round once.
    pub(crate) inner: U,
    /// Measuring kit injected at `Linter::new` or `Linter::instrumented`.
    pub(crate) kit: K,
}

impl<U: QueryUseCase, K: Instruments> QueryUseCase for Measured<U, K> {
    fn query(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        if requests.is_empty() {
            return Vec::new();
        }
        let rows_in = u64::try_from(requests.len()).unwrap_or(u64::MAX);
        let start = self.kit.enter(PointName::from(SdkPoint::LinterLint));
        let mut guard = LintLeaveGuard {
            kit: &self.kit,
            start: Some(start),
            rows_in,
            rows_out: 0_u64,
        };
        let answers = self.inner.query(requests);
        guard.rows_out = u64::try_from(answers.len()).unwrap_or(u64::MAX);
        drop(guard);
        answers
    }
}
