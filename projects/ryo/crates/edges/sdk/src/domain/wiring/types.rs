//! Shared static environments (`SdkSyntaxEnv`, `SdkCheckEnv`, `SdkLowerEnv`) and zero-erasure
//! shared wrappers for SDK query composition.

use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{JudgedQuery, Lower, LowerRequest, Plan, PlanError, StepNodes, WorkerRule};
use ryo_relations::catalog::service::CatalogReader;
use ryo_relations::description::service::DescriptionReader;
use ryo_relations::terms::service::VocabularyReader;
use ryo_relations::{CatalogService, DescriptionService, KindVocabularies};
use ryo_ryoql::check::service::CheckEnv;
use ryo_ryoql::syntax::errors::SyntaxError;
use ryo_ryoql::syntax::interface::Syntax;
use ryo_ryoql::syntax::types::{
    FragmentProgram, ParsedQueryBundle, QuerySourceId, QueryView, RyoQlQuery, WrittenProgram,
};
use ryo_ryoql::{
    Attribution, Check, CheckError, CheckedQuery, ParsedModules, QueryRequest as RyoQlCheckRequest,
    QuerySummary, SyntaxService,
};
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

/// The SDK run composition module selects this grammar for program loading and checking.
#[derive(Debug)]
pub(crate) struct SdkSyntaxEnv<K>(PhantomData<K>);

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
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<K>;
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<K>,
        ryo_plan::ArgumentsService<K>,
        ryo_plan::OperatorsService<
            ryo_plan::ArgumentsService<K>,
            ryo_plan::ParsersService<ryo_plan::ArgumentsService<K>, K>,
            ryo_plan::TextOpsService<
                ryo_plan::ArgumentsService<K>,
                ryo_plan::ParsersService<ryo_plan::ArgumentsService<K>, K>,
                K,
            >,
            K,
        >,
        K,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<K>, K>;
    type Typing = ryo_plan::TypingService<
        CatalogReader<CatalogService, K>,
        DescriptionReader<DescriptionService, K>,
        VocabularyReader<K>,
        K,
    >;
    type Passes = PassesService<K>;
    type Partition = PartitionService<K>;
    type Instruments = K;
}
