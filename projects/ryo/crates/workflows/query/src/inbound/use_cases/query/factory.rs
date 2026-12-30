//! Crate-visible factory constructing `QueryUseCaseImpl` behind `QueryUseCase`.

use super::interface::{FileLoaderServicePort, QuerySinkServicePort, QueryUseCase};
use super::types::{
    CacheIdentityDomain, ClauseCount, CompiledMultiPack, CompiledPack, ExpectedHostedSchema,
    PackRuleOrdinal, ProgramFingerprint, ScreeningPolicy, SyntaxKindName,
};
use super::use_case::{QueryEnv, QueryUseCaseImpl};
use crate::application::batch::interface::BatchServicePort;
use crate::application::compile::interface::CompileServicePort;
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_operators::compare::schema::{CompareProgram, ExtractProgram};
use ryo_operators::direct_match::schema::DirectProgram;
use std::marker::PhantomData;

impl CompiledPack {
    /// Borrow the physically compiled Stage-1 direct-match program.
    #[must_use = "use the borrowed compiled direct-match program"]
    pub const fn program(&self) -> &DirectProgram {
        &self.program
    }

    /// Return the internally derived content-addressed fingerprint.
    #[must_use = "use the compiled pack fingerprint"]
    pub const fn fingerprint(&self) -> ProgramFingerprint {
        self.fingerprint
    }

    /// Return the validated hit-identity domain enforced on warm-cache access.
    #[must_use = "use the compiled pack cache identity domain"]
    pub const fn domain(&self) -> CacheIdentityDomain {
        self.domain
    }

    /// Borrow the ordered vocabulary syntax kind names indexed by `KindBits`.
    #[must_use = "use the compiled pack vocabulary syntax kind names"]
    pub fn kind_names(&self) -> &[SyntaxKindName] {
        &self.kind_names
    }
}

impl CompiledMultiPack {
    /// Return whether an ordinary Stage-1 match program is present.
    #[must_use = "check whether a Stage-1 match program is present"]
    pub const fn has_match_program(&self) -> Flag {
        self.has_match_program
    }

    /// Borrow the active Stage-1 match program (`empty_program` when extract-only or compare-only).
    #[must_use = "use the borrowed Stage-1 match program"]
    pub const fn match_program(&self) -> &DirectProgram {
        &self.match_program
    }

    /// Borrow the mapping from compiled Stage-1 match rule ordinal to caller pack rule ordinal.
    #[must_use = "use the Stage-1 match rule ordinal mapping"]
    pub fn match_rule_ordinals(&self) -> &[PackRuleOrdinal] {
        &self.match_rule_ordinals
    }

    /// Borrow the compiled Stage-1 summary extraction program.
    #[must_use = "use the borrowed Stage-1 extraction program"]
    pub const fn extract(&self) -> &ExtractProgram {
        &self.extract
    }

    /// Borrow the compiled Stage-2 hash-indexed comparison program.
    #[must_use = "use the borrowed Stage-2 comparison program"]
    pub const fn compare(&self) -> &CompareProgram {
        &self.compare
    }

    /// Borrow the mapping from compiled Stage-2 compare rule ordinal to caller pack rule ordinal.
    #[must_use = "use the Stage-2 compare rule ordinal mapping"]
    pub fn compare_rule_ordinals(&self) -> &[PackRuleOrdinal] {
        &self.compare_rule_ordinals
    }

    /// Borrow the expected caller-hosted relation schemas validated before Stage-2 execution.
    #[must_use = "use the expected caller-hosted relation schemas"]
    pub fn expected_hosted_schemas(&self) -> &[ExpectedHostedSchema] {
        &self.expected_hosted_schemas
    }

    /// Return the internally derived SHA-256 fingerprint covering all stages and schemas.
    #[must_use = "use the compiled multi-file pack fingerprint"]
    pub const fn fingerprint(&self) -> ProgramFingerprint {
        self.fingerprint
    }

    /// Return the number of Stage-1 extraction clauses compiled.
    #[must_use = "use the compiled Stage-1 extraction clause count"]
    pub const fn extract_clauses(&self) -> ClauseCount {
        self.extract_clauses
    }

    /// Return the number of Stage-2 comparison clauses compiled.
    #[must_use = "use the compiled Stage-2 comparison clause count"]
    pub const fn compare_clauses(&self) -> ClauseCount {
        self.compare_clauses
    }
}

/// Static environment binding the injected compile, batch, streaming handles, and instrumentation.
struct WiredQueryEnv<C, B, L, K, I>(PhantomData<fn(C, B, L, K, I)>);

impl<C, B, L, K, I> QueryEnv for WiredQueryEnv<C, B, L, K, I>
where
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    L: FileLoaderServicePort,
    K: QuerySinkServicePort,
    I: Instruments + Send + Sync,
{
    type Compile = C;
    type Batch = B;
    type Loader = L;
    type Sink = K;
    type Instruments = I;
}

/// Construct a [`QueryUseCase`] from injected compile, batch, and instrumentation services.
pub(crate) fn new<C, B, L, K, I>(
    compile: C,
    batch: B,
    screening: ScreeningPolicy,
    instruments: I,
) -> impl QueryUseCase<Loader = L, Sink = K>
where
    C: CompileServicePort + Send + Sync,
    B: BatchServicePort + Send + Sync,
    L: FileLoaderServicePort,
    K: QuerySinkServicePort,
    I: Instruments + Send + Sync,
{
    QueryUseCaseImpl::<WiredQueryEnv<C, B, L, K, I>>::new(compile, batch, screening, instruments)
}
