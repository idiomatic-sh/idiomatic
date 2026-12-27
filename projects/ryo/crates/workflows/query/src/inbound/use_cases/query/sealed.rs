//! Sealed compiled executables binding compiled programs, language providers, and derived fingerprints.

use super::errors::SealedCompileError;
use super::types::{CacheIdentityDomain, DescriptorSetting, ProgramFingerprint};
use instrumentation::Instruments;
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, ScopedAnnotation, SuppressionRequest,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{NameText, SyntaxAcceptance};
use ryo_operators::compare::interface::CompareServicePort as _;
use ryo_operators::compare::schema::{CompareProgram, ExtractProgram};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{DirectProgram, ProgramProfile};
use ryo_plan::compare_plan::types::{
    CompareCellType, ComparePlan, ExtractPlan, QueryPlan, StageOneMatch,
};
use ryo_plan::pattern_plan::types::MatchPlan;
use sha2::{Digest as _, Sha256};
use std::cell::Cell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// Internal cache schema domain separator baked into all derived sealed program fingerprints.
const CACHE_SCHEMA_DOMAIN: &[u8] = b"ryo-cache-v4\0";
/// Domain tag separating Stage-1 single-file pack fingerprints from 2-stage multi-file queries.
const STAGE_ONE_DOMAIN: &[u8] = b"sealed-direct-v1\0";
/// Domain tag separating 2-stage multi-file query fingerprints.
const MULTI_FILE_DOMAIN: &[u8] = b"sealed-multi-v1\0";

/// Whether a hosted relation column permits `CompareCell::Absent` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColumnNullability {
    /// Every row must provide a non-absent cell matching the declared `CompareCellType`.
    NonNull,
    /// Rows may supply `CompareCell::Absent` in addition to the declared `CompareCellType`.
    Nullable,
}

/// One expected column definition inside an [`ExpectedHostedSchema`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExpectedHostedColumn {
    /// Exact required column name at this positional index.
    pub name: Box<str>,
    /// Exact required logical cell type.
    pub cell_type: CompareCellType,
    /// Whether `CompareCell::Absent` is permitted for this column.
    pub nullability: ColumnNullability,
}

/// Complete expected schema of one caller-hosted relation validated before Stage-2 execution.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExpectedHostedSchema {
    /// Exact required relation name.
    pub name: Box<str>,
    /// Exact required ordered column definitions.
    pub columns: Box<[ExpectedHostedColumn]>,
}

/// Deterministic SHA-256 `Hasher` adapter for domain-separated hashing of IR plans and metadata.
struct Sha256Hasher {
    /// Underlying incremental SHA-256 state.
    inner: Sha256,
}

impl Sha256Hasher {
    /// Construct a fresh SHA-256 hasher seeded with `domain`.
    fn new(domain: &[u8]) -> Self {
        let mut inner = Sha256::new();
        inner.update(CACHE_SCHEMA_DOMAIN);
        inner.update(domain);
        Self { inner }
    }

    /// Feed a length-prefixed byte slice directly into the SHA-256 stream.
    fn write_len_bytes(&mut self, bytes: &[u8]) {
        self.write_count(bytes.len());
        self.inner.update(bytes);
    }

    /// Feed a `usize` value in canonical little-endian 64-bit encoding.
    fn write_count(&mut self, value: usize) {
        let wide = super::constants::usize_to_u64(value);
        self.inner.update(wide.to_le_bytes());
    }

    /// Feed provider name, authoritative behavioral identity, vocabulary, and capability contract into `self`.
    fn write_provider_contract(
        &mut self,
        adapter_id: &str,
        provider_identity: &str,
        vocab: &WalkVocabulary,
        capabilities: ProviderCapabilities,
    ) {
        self.write_len_bytes(adapter_id.as_bytes());
        self.write_len_bytes(provider_identity.as_bytes());
        self.write_count(vocab.node_kinds.0);
        self.write_count(vocab.roots.len());
        for root in &vocab.roots {
            self.write_len_bytes(root.0.as_bytes());
        }
        self.write_count(vocab.kinds.0.len());
        for kind in &vocab.kinds.0 {
            self.write_len_bytes(kind.0.as_bytes());
        }
        self.write_count(vocab.fields.0.len());
        for field in &vocab.fields.0 {
            self.write_len_bytes(field.0.as_bytes());
        }
        self.write_count(vocab.fixed.0.len());
        for fixed in &vocab.fixed.0 {
            self.write_len_bytes(fixed.0.as_bytes());
        }
        self.write_count(vocab.grammar.len());
        for closure in &vocab.grammar {
            closure.root.hash(self);
            closure.children.hash(self);
            closure.descendants.hash(self);
        }
        capabilities.hash(self);
    }

    /// Finalize into a [`ProgramFingerprint`].
    fn finish_fingerprint(self) -> ProgramFingerprint {
        ProgramFingerprint::from_digest(self.inner.finalize().into())
    }
}

impl Hasher for Sha256Hasher {
    fn finish(&self) -> u64 {
        0_u64
    }

    fn write(&mut self, bytes: &[u8]) {
        self.write_len_bytes(bytes);
    }
}

/// Whether `open_tree` executed during the current file step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TreeOpenStatus {
    /// `open_tree` has not run for this file (for example, pre-parse screening skipped it).
    Unopened,
    /// `open_tree` ran for this file.
    Opened,
}

/// Zero-overhead provider observer recording whether `open_tree` ran during one file step.
pub(crate) struct ObservedProvider<'a, P> {
    /// Underlying native language provider.
    inner: &'a P,
    /// Worker-local status set whenever `open_tree` is invoked.
    opened: Rc<Cell<TreeOpenStatus>>,
}

impl<'a, P> ObservedProvider<'a, P> {
    /// Wrap `inner` with the worker-local `opened` observation cell.
    pub(crate) const fn new(inner: &'a P, opened: Rc<Cell<TreeOpenStatus>>) -> Self {
        Self { inner, opened }
    }
}

impl<P: PolicyServicePort> PolicyServicePort for ObservedProvider<'_, P> {
    type Facts = P::Facts;

    fn prepare(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        facts: &mut Self::Facts,
    ) {
        self.inner.prepare(source, annotations, facts);
    }

    fn decide(&self, facts: &Self::Facts, request: SuppressionRequest<'_>) -> Disposition {
        self.inner.decide(facts, request)
    }
}

/// Session adapter for [`ObservedProvider`] marking `opened` before delegating to `P::Session`.
pub(crate) struct ObservedSession<'a, S> {
    /// Inner provider session.
    inner: S,
    /// Shared worker-local status recording whether `open_tree` executed.
    opened: &'a Cell<TreeOpenStatus>,
}

impl<'a, P, C> From<(&'a ObservedProvider<'_, P>, &'a mut C, &'a mut P::Storage)>
    for ObservedSession<'a, P::Session<'a, C>>
where
    P: SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort + 'a,
{
    fn from(
        (provider, consumer, storage): (&'a ObservedProvider<'_, P>, &'a mut C, &'a mut P::Storage),
    ) -> Self {
        Self {
            inner: P::Session::from((provider.inner, consumer, storage)),
            opened: provider.opened.as_ref(),
        }
    }
}

impl<S: SyntaxTreeSessionServicePort> SyntaxTreeSessionServicePort for ObservedSession<'_, S> {
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.opened.set(TreeOpenStatus::Opened);
        self.inner.open_tree(file, source)
    }
}

impl<P: SyntaxTreeProviderServicePort> SyntaxTreeProviderServicePort for ObservedProvider<'_, P> {
    type Storage = P::Storage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ObservedSession<'a, P::Session<'a, C>>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.inner.storage()
    }

    fn grammar(&self) -> WalkVocabulary {
        self.inner.grammar()
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.inner.capabilities()
    }

    fn provider_identity(&self) -> String {
        self.inner.provider_identity()
    }
}

/// Instantiate one worker-local `DirectMatchServicePort` bound to `(provider, instruments)`.
pub(crate) fn build_direct_match<'a, P, I>(
    provider: &'a P,
    instruments: I,
) -> impl DirectMatchServicePort + 'a
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort,
    I: Instruments + 'a,
{
    let sc_eval = ryo_operators::direct_match::concepts::evaluator::factory::new(
        provider,
        ryo_operators::direct_match::concepts::flow_reachability::factory::new(instruments.clone()),
        instruments.clone(),
    );
    let eval = ryo_operators::direct_match::concepts::evaluator::factory::new(
        provider,
        ryo_operators::direct_match::concepts::flow_reachability::factory::new(instruments.clone()),
        instruments.clone(),
    );
    let pass = ryo_operators::walk_runner::concepts::walk_pass::factory::new(
        ryo_operators::direct_match::concepts::screener::factory::new(sc_eval, instruments.clone()),
        ryo_operators::direct_match::concepts::token_roots::factory::new(instruments.clone()),
        instruments.clone(),
    );
    let runner = ryo_operators::walk_runner::factory::new(
        pass,
        ryo_operators::direct_match::concepts::matcher::factory::new(instruments.clone()),
        ryo_operators::direct_match::concepts::trie_dispatch::factory::new(instruments.clone()),
        eval,
        instruments.clone(),
    );
    ryo_operators::factory::new(provider, runner, instruments)
}

/// Instantiate one worker-local `ExecuteServicePort` bound strictly to `(program, provider, instruments)`.
pub(crate) fn build_worker_engine<'a, P, I>(
    program: DirectProgram,
    provider: &'a P,
    instruments: I,
) -> impl ExecuteServicePort + 'a
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort,
    I: Instruments + 'a,
{
    let direct_match = build_direct_match(provider, instruments.clone());
    ryo_engine::factory::new(program, direct_match, instruments)
}

/// Sealed Stage-1 executable binding one compiled `DirectProgram`, its native provider `P`,
/// its internally derived `ProgramFingerprint`, and its validated hit-identity domain.
#[derive(Clone, Debug)]
pub struct SealedQuery<P> {
    /// Compiled Stage-1 direct-match program bound to `provider`.
    program: DirectProgram,
    /// Native language syntax-tree and suppression-policy provider.
    provider: P,
    /// SHA-256 fingerprint derived internally from `program`, `provider`, rules, and settings.
    fingerprint: ProgramFingerprint,
    /// Validated hit-identity domain enforced on warm-cache decode and insertion.
    domain: CacheIdentityDomain,
    /// Ordered vocabulary syntax kind names indexed by `KindBits` for explain/profile reporting.
    kind_names: Box<[Box<str>]>,
}

impl<P> SealedQuery<P>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
{
    /// Compile `plans` against `provider`'s live grammar and capabilities, sealing the resulting
    /// `DirectProgram` together with `provider` and its internally derived [`ProgramFingerprint`].
    ///
    /// # Errors
    /// Returns [`SealedCompileError::EmptyProviderIdentity`] if `provider.provider_identity()` is
    /// empty or whitespace-only, or propagates any physical compilation / provider-capability
    /// refusal from `CompilerServicePort`.
    pub fn compile(
        provider: P,
        adapter_id: &str,
        rule_names: &[Box<str>],
        settings: &[DescriptorSetting],
        plans: &[MatchPlan],
        instruments: impl Instruments,
    ) -> Result<Self, SealedCompileError> {
        let vocab = provider.grammar();
        let capabilities = provider.capabilities();
        let provider_identity = provider.provider_identity();
        if provider_identity.trim().is_empty() {
            return Err(SealedCompileError::EmptyProviderIdentity);
        }
        let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(instruments);
        let program = compiler.compile_with_capabilities(&vocab.grammar, capabilities, plans)?;

        let mut hasher = Sha256Hasher::new(STAGE_ONE_DOMAIN);
        hasher.write_provider_contract(
            adapter_id,
            provider_identity.as_str(),
            &vocab,
            capabilities,
        );
        hasher.write_count(rule_names.len());
        for name in rule_names {
            hasher.write_len_bytes(name.as_bytes());
        }
        hasher.write_count(settings.len());
        for setting in settings {
            hasher.write_len_bytes(setting.key.as_bytes());
            hasher.write_len_bytes(setting.value.as_bytes());
        }
        hasher.write_count(plans.len());
        for plan in plans {
            plan.hash(&mut hasher);
        }
        hasher.write_count(program.profile.rules.0);
        hasher.write_count(program.profile.clauses.0);
        let fingerprint = hasher.finish_fingerprint();

        let domain = CacheIdentityDomain {
            rule_count: program.profile.rules.0,
            kind_count: vocab.kinds.0.len(),
        };
        let kind_names: Box<[Box<str>]> =
            vocab.kinds.0.iter().map(|kind| Box::from(kind.0)).collect();
        Ok(Self {
            program,
            provider,
            fingerprint,
            domain,
            kind_names,
        })
    }

    /// Return the internally derived content-addressed [`ProgramFingerprint`].
    #[must_use]
    pub const fn fingerprint(&self) -> ProgramFingerprint {
        self.fingerprint
    }

    /// Return the validated hit-identity domain for warm-cache verification.
    #[must_use]
    pub const fn domain(&self) -> CacheIdentityDomain {
        self.domain
    }

    /// Borrow the static compile-time [`ProgramProfile`] for explain/hygiene inspection.
    #[must_use]
    pub const fn program_profile(&self) -> &ProgramProfile {
        &self.program.profile
    }

    /// Borrow the ordered vocabulary syntax kind names indexed by `KindBits`.
    #[must_use]
    pub fn kind_names(&self) -> &[Box<str>] {
        &self.kind_names
    }

    /// Borrow the compiled [`DirectProgram`] for worker-local execution.
    pub(crate) const fn program(&self) -> &DirectProgram {
        &self.program
    }

    /// Construct a worker-local `DirectMatchServicePort` bound strictly to this sealed provider.
    pub(crate) fn build_worker_direct_match<I>(
        &self,
        instruments: I,
    ) -> impl DirectMatchServicePort + '_
    where
        I: Instruments,
    {
        build_direct_match(&self.provider, instruments)
    }
}

/// Compiled Stage-1 ordinary match program attached to a [`SealedMultiFileQuery`].
#[derive(Clone, Debug)]
pub(crate) enum CompiledStageOneMatch {
    /// No ordinary Stage-1 match plan was supplied.
    Absent,
    /// Physically compiled ordinary Stage-1 match program.
    Present(Box<DirectProgram>),
}

/// Inputs required to compile a fused multi-rule 2-stage pack into [`SealedMultiFileQuery`].
#[derive(Clone, Debug)]
pub struct MultiFilePackInputs<'a> {
    /// Logical adapter identifier baked into the derived cache fingerprint.
    pub adapter_id: &'a str,
    /// Stage-1 ordinary match plans for rules declaring single-file matching.
    pub match_plans: &'a [MatchPlan],
    /// Caller-assigned rule ordinal corresponding to each plan in `match_plans`.
    pub match_rule_ordinals: Vec<usize>,
    /// Merged Stage-1 summary extraction plan across all pack rules.
    pub extract_plan: &'a ExtractPlan,
    /// Stage-2 comparison plans for rules declaring cross-file comparisons.
    pub compare_plans: &'a [ComparePlan],
    /// Caller-assigned rule ordinal corresponding to each plan in `compare_plans`.
    pub compare_rule_ordinals: Vec<usize>,
    /// Expected caller-hosted relation schemas validated prior to Stage-2 execution.
    pub expected_hosted_schemas: Vec<ExpectedHostedSchema>,
}

/// Sealed 2-stage multi-file executable retaining the compiled ordinary Stage-1 `DirectProgram`,
/// Stage-1 `ExtractProgram`, Stage-2 `CompareProgram`, expected hosted schemas, and provider `P`.
#[derive(Clone, Debug)]
pub struct SealedMultiFileQuery<P> {
    /// Physically compiled ordinary Stage-1 match program when declared in the query plan.
    stage_one_match: CompiledStageOneMatch,
    /// Mapping from compiled Stage-1 rule ordinal to caller-assigned pack rule ordinal.
    match_rule_ordinals: Box<[usize]>,
    /// Zero-clause `DirectProgram` used to run canonical `execute_diagnosed` on screened files.
    empty_program: DirectProgram,
    /// Physically compiled Stage-1 summary extraction program (compiled with `provider.capabilities()`).
    extract: ExtractProgram,
    /// Physically compiled Stage-2 hash-indexed comparison program.
    compare: CompareProgram,
    /// Mapping from compiled Stage-2 rule ordinal to caller-assigned pack rule ordinal.
    compare_rule_ordinals: Box<[usize]>,
    /// Complete expected hosted relation schemas validated before Stage-2 execution.
    expected_hosted_schemas: Vec<ExpectedHostedSchema>,
    /// Native language syntax-tree and suppression-policy provider bound at compile time.
    provider: P,
    /// Internally derived SHA-256 fingerprint covering all stages, schemas, and provider contract.
    fingerprint: ProgramFingerprint,
}

impl<P> SealedMultiFileQuery<P>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
{
    /// Compile all stages of `query_plan` against `provider`'s live grammar and capabilities,
    /// physically retaining the ordinary Stage-1 `DirectProgram` alongside `ExtractProgram` and
    /// `CompareProgram`.
    ///
    /// # Errors
    /// Returns [`SealedCompileError::EmptyProviderIdentity`] if `provider.provider_identity()` is
    /// empty or whitespace-only, or rejects unsupported provider properties, invalid regexes,
    /// Cartesian joins, or schema errors.
    pub fn compile(
        provider: P,
        adapter_id: &str,
        query_plan: &QueryPlan,
        expected_hosted_schemas: Vec<ExpectedHostedSchema>,
        instruments: impl Instruments,
    ) -> Result<Self, SealedCompileError> {
        let (match_plans, match_ordinals): (Vec<MatchPlan>, Vec<usize>) =
            match &query_plan.match_plan {
                StageOneMatch::Absent => (Vec::new(), Vec::new()),
                StageOneMatch::Present(plan) => (vec![plan.as_ref().clone()], vec![0_usize]),
            };
        let (compare_plans, compare_ordinals): (Vec<ComparePlan>, Vec<usize>) =
            if query_plan.compare_plan.clauses.is_empty() {
                (Vec::new(), Vec::new())
            } else {
                (vec![query_plan.compare_plan.clone()], vec![0_usize])
            };
        Self::compile_pack(
            provider,
            MultiFilePackInputs {
                adapter_id,
                match_plans: &match_plans,
                match_rule_ordinals: match_ordinals,
                extract_plan: &query_plan.extract_plan,
                compare_plans: &compare_plans,
                compare_rule_ordinals: compare_ordinals,
                expected_hosted_schemas,
            },
            instruments,
        )
    }

    /// Compile a fused multi-rule 2-stage pack against `provider`'s live grammar and capabilities,
    /// preserving each rule's caller-assigned ordinal across both Stage-1 matches and Stage-2 comparisons.
    ///
    /// # Errors
    /// Returns [`SealedCompileError::EmptyProviderIdentity`] if `provider.provider_identity()` is
    /// empty or whitespace-only, or rejects unsupported provider properties, invalid regexes,
    /// Cartesian joins, or schema errors.
    pub fn compile_pack(
        provider: P,
        inputs: MultiFilePackInputs<'_>,
        instruments: impl Instruments,
    ) -> Result<Self, SealedCompileError> {
        let MultiFilePackInputs {
            adapter_id,
            match_plans,
            match_rule_ordinals,
            extract_plan,
            compare_plans,
            compare_rule_ordinals,
            expected_hosted_schemas,
        } = inputs;
        let vocab = provider.grammar();
        let capabilities = provider.capabilities();
        let provider_identity = provider.provider_identity();
        if provider_identity.trim().is_empty() {
            return Err(SealedCompileError::EmptyProviderIdentity);
        }
        let compiler =
            ryo_operators::direct_match::concepts::compiler::factory::new(instruments.clone());
        let empty_program =
            compiler.compile_with_capabilities(&vocab.grammar, capabilities, &[])?;
        let stage_one_match = if match_plans.is_empty() {
            CompiledStageOneMatch::Absent
        } else {
            CompiledStageOneMatch::Present(Box::new(compiler.compile_with_capabilities(
                &vocab.grammar,
                capabilities,
                match_plans,
            )?))
        };
        let compare_service = ryo_operators::compare::factory::new(instruments);
        let extract = compare_service.compile_extract_with_capabilities(
            &vocab.grammar,
            capabilities,
            extract_plan,
        )?;
        let compare = if compare_plans.is_empty() {
            compare_service.compile(&[])?
        } else {
            compare_service.compile(compare_plans)?
        };

        let mut hasher = Sha256Hasher::new(MULTI_FILE_DOMAIN);
        hasher.write_provider_contract(
            adapter_id,
            provider_identity.as_str(),
            &vocab,
            capabilities,
        );
        hasher.write_count(match_plans.len());
        for plan in match_plans {
            plan.hash(&mut hasher);
        }
        extract_plan.hash(&mut hasher);
        hasher.write_count(compare_plans.len());
        for plan in compare_plans {
            plan.hash(&mut hasher);
        }
        expected_hosted_schemas.hash(&mut hasher);
        let (rule_count, clause_count) = match &stage_one_match {
            CompiledStageOneMatch::Absent => (0_usize, 0_usize),
            CompiledStageOneMatch::Present(prog) => (prog.profile.rules.0, prog.profile.clauses.0),
        };
        hasher.write_count(rule_count);
        hasher.write_count(clause_count);
        let fingerprint = hasher.finish_fingerprint();

        Ok(Self {
            stage_one_match,
            match_rule_ordinals: match_rule_ordinals.into_boxed_slice(),
            empty_program,
            extract,
            compare,
            compare_rule_ordinals: compare_rule_ordinals.into_boxed_slice(),
            expected_hosted_schemas,
            provider,
            fingerprint,
        })
    }

    /// Return the internally derived [`ProgramFingerprint`] for this sealed multi-file query.
    #[must_use]
    pub const fn fingerprint(&self) -> ProgramFingerprint {
        self.fingerprint
    }

    /// Borrow the compiled Stage-1 extraction program.
    #[must_use]
    pub const fn extract(&self) -> &ExtractProgram {
        &self.extract
    }

    /// Borrow the compiled Stage-2 comparison program.
    #[must_use]
    pub const fn compare(&self) -> &CompareProgram {
        &self.compare
    }

    /// Borrow the expected hosted relation schemas validated before Stage-2 execution.
    #[must_use]
    pub fn expected_hosted_schemas(&self) -> &[ExpectedHostedSchema] {
        &self.expected_hosted_schemas
    }

    /// Return the number of compiled ordinary Stage-1 match clauses retained in `stage_one_match`.
    #[must_use]
    pub fn match_clause_count(&self) -> usize {
        match &self.stage_one_match {
            CompiledStageOneMatch::Absent => 0_usize,
            CompiledStageOneMatch::Present(prog) => prog.profile.clauses.0,
        }
    }

    /// Map a compiled Stage-1 match rule ordinal back to its caller-assigned pack rule ordinal.
    #[inline]
    pub(crate) fn map_match_rule(&self, compiled_rule: usize) -> usize {
        match self.match_rule_ordinals.get(compiled_rule) {
            Some(&ordinal) => ordinal,
            None => compiled_rule,
        }
    }

    /// Map a compiled Stage-2 compare rule ordinal back to its caller-assigned pack rule ordinal.
    #[inline]
    pub(crate) fn map_compare_rule(&self, compiled_rule: usize) -> usize {
        match self.compare_rule_ordinals.get(compiled_rule) {
            Some(&ordinal) => ordinal,
            None => compiled_rule,
        }
    }

    /// Borrow the compiled Stage-1 ordinary match program state.
    pub(crate) const fn stage_one_match(&self) -> &CompiledStageOneMatch {
        &self.stage_one_match
    }

    /// Borrow the `DirectProgram` bound to each worker engine (`empty_program` when extract-only).
    pub(crate) fn worker_match_program(&self) -> &DirectProgram {
        match &self.stage_one_match {
            CompiledStageOneMatch::Absent => &self.empty_program,
            CompiledStageOneMatch::Present(prog) => prog,
        }
    }

    /// Borrow the zero-clause diagnostic validation program.
    pub(crate) const fn empty_program(&self) -> &DirectProgram {
        &self.empty_program
    }

    /// Borrow the bound native provider for worker-local observed engine construction.
    pub(crate) const fn provider(&self) -> &P {
        &self.provider
    }
}
