//! Shared static environments (`SdkSyntaxEnv`, `SdkCheckEnv`, `SdkLowerEnv`) and [`Measured`]
//! instrumentation wrapper for SDK query composition.

use core::marker::PhantomData;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, PointName, count_literal, point_literal,
};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::{QueryError, QueryReport, QueryRequest};
use ryo_relations::{CatalogService, DescriptionService, TermsService};
use ryo_ryoql::SyntaxService;
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::syntax::service::SyntaxEnv;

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

/// Static [`SyntaxEnv`] binding the SDK's injected measurement kit `K`.
#[derive(Debug)]
pub(crate) struct SdkSyntaxEnv<K>(PhantomData<K>);

impl<K: Instruments> SyntaxEnv for SdkSyntaxEnv<K> {
    type Instruments = K;
}

/// Static [`CheckEnv`] binding syntax, relation catalog, operator catalog, and kit `K`.
#[derive(Debug)]
pub(crate) struct SdkCheckEnv<K>(PhantomData<K>);

impl<K: Instruments> CheckEnv for SdkCheckEnv<K> {
    type Syntax = SyntaxService<SdkSyntaxEnv<K>>;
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
        let answers = self.inner.query(requests);
        let rows_out = u64::try_from(answers.len()).unwrap_or(u64::MAX);
        self.kit.leave(
            start,
            &[
                MeasurementCount {
                    name: CountName::from(SdkCount::RowsIn),
                    value: CountAmount::from(rows_in),
                },
                MeasurementCount {
                    name: CountName::from(SdkCount::RowsOut),
                    value: CountAmount::from(rows_out),
                },
            ],
        );
        answers
    }
}
