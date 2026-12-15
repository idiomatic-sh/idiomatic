//! Static syntax environment (`SdkSyntaxEnv`) and zero-erasure
//! shared wrappers for SDK query composition.

use core::marker::PhantomData;
use ryo_plan::{
    lower::errors::PlanError,
    lower::interface::LowerServicePort,
    lower::types::{JudgedQuery, LowerRequest, Plan, StepNodes, WorkerRule},
};
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::ryo_ql_syntax::errors::SyntaxError;
use ryo_ryoql::ryo_ql_syntax::interface::Syntax;
use ryo_ryoql::ryo_ql_syntax::types::{
    FragmentProgram, ParsedQueryBundle, QuerySourceId, QueryView, RyoQlQuery, WrittenProgram,
};
use ryo_ryoql::{
    Attribution, Check, CheckError, CheckedQuery, ParsedModules, QueryRequest as RyoQlCheckRequest,
    QuerySummary,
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

/// The SDK selects this grammar for program loading and checking.
#[derive(Debug)]
pub(crate) struct SdkSyntaxEnv<K>(PhantomData<K>);

/// Shared SDK choices for syntax, relation and operator catalogs, and measurements.
#[derive(Debug)]
pub(crate) struct SdkCheckEnv<K>(PhantomData<K>);
