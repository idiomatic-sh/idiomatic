//! Application service compiling Stage-1 rule packs and 2-stage multi-file queries.

use super::constants::{MULTI_FILE_DOMAIN, PROVIDER_CONTRACT_DOMAIN, STAGE_ONE_DOMAIN};
use super::errors::CompileError;
use super::interface::CompileServicePort;
use super::types::{
    BuiltinFilesSchemaNames, CompileMultiPackInput, CompileMultiPlansInput, CompilePoint,
    CompileQueryPlanInput, CompileRuleOrdinal, CompileStageOneInput, CompileStageOnePlansInput,
    CompiledClauseCount, CompiledKindCount, CompiledKindName, CompiledMultiFileData,
    CompiledRuleCount, CompiledStageOneData, CompiledStageOneMatch, DigestBytes,
    ExpectedHostedSpec, HostedNullability, ProviderCompileMeta,
};
use instrumentation::{Instruments, PointName};
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort;
use ryo_plan::compare_plan::interface::ComparePlanServicePort;
use ryo_plan::compare_plan::types::{
    CompareCellType, ComparePlan, ExtractClause, ExtractPlan, QueryPlan, RelationColumnSchema,
    RelationSchema, StageOneMatch,
};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort;
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldWord,
    FixedName, GrammarClosure, KindVocabulary, KindWord, LanguageName, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};

/// Collaborator environment required by [`CompileService`].
pub(super) trait CompileEnv: Send + Sync {
    /// Stage-1 pattern planner port.
    type PatternPlan: PatternPlanServicePort + Send + Sync;
    /// Multi-stage query planner port.
    type ComparePlan: ComparePlanServicePort + Send + Sync;
    /// Stage-1 physical direct-match compiler port.
    type Compiler: CompilerServicePort + Send + Sync;
    /// Stage-2 physical extract and compare compiler port.
    type Compare: CompareServicePort + Send + Sync;
    /// Performance instrumentation recorder.
    type Instruments: Instruments + Send + Sync;
}

/// Nominal owned relation name key stored in compile-time schema tables.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct OwnedRelationKey(Box<str>);

/// Prepared RyoQL kind vocabulary paired with its node-kind count.
struct PreparedVocabulary {
    /// Vocabulary passed into RyoQL pattern and compare planners.
    vocab: KindVocabulary,
    /// Exact count of syntax node kinds.
    node_count: Count,
}

/// Nominal relation or column name key used during compile-time schema validation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct SchemaNameKey<'a>(&'a str);

/// Nominal domain tag passed when initializing [`FingerprintHasher`].
#[derive(Clone, Copy)]
struct DigestDomain(&'static [u8]);

/// Nominal length value encoded as a deterministic 8-byte little-endian frame into [`FingerprintHasher`].
#[derive(Clone, Copy)]
struct DigestCount(usize);

/// Nominal borrowed text framed into [`FingerprintHasher`].
#[derive(Clone, Copy)]
struct DigestText<'a>(&'a str);

/// Domain-separated SHA-256 accumulator implementing `Hasher` for zero-allocation IR hashing.
struct FingerprintHasher {
    /// Running SHA-256 state.
    hasher: Sha256,
}

impl FingerprintHasher {
    /// Start a new digest tagged with `domain`.
    fn start(domain: DigestDomain) -> Self {
        let mut hasher = Sha256::new();
        let len = match u64::try_from(domain.0.len()) {
            Ok(wide) => wide,
            Err(_) => u64::MAX,
        };
        hasher.update(len.to_le_bytes());
        hasher.update(domain.0);
        Self { hasher }
    }

    /// Append one count as deterministic little-endian 8-byte frame.
    fn push_count(&mut self, count: DigestCount) {
        let wide = match u64::try_from(count.0) {
            Ok(converted) => converted,
            Err(_) => u64::MAX,
        };
        self.hasher.update(wide.to_le_bytes());
    }

    /// Append one length-prefixed UTF-8 string.
    fn push_text(&mut self, text: DigestText<'_>) {
        let bytes = text.0.as_bytes();
        let len = match u64::try_from(bytes.len()) {
            Ok(wide) => wide,
            Err(_) => u64::MAX,
        };
        self.hasher.update(len.to_le_bytes());
        self.hasher.update(bytes);
    }

    /// Append one [`GrammarClosure`] with explicit little-endian `u16` framing.
    fn push_grammar_rule(&mut self, rule: &GrammarClosure) {
        self.write_u16(rule.root);
        self.push_count(DigestCount(rule.children.len()));
        for &child in &rule.children {
            self.write_u16(child);
        }
        self.push_count(DigestCount(rule.descendants.len()));
        for &desc in &rule.descendants {
            self.write_u16(desc);
        }
    }

    /// Append one expected hosted relation schema with explicit column framing.
    fn push_hosted_spec(&mut self, spec: &ExpectedHostedSpec) {
        self.push_text(DigestText(spec.relation_name.0.as_ref()));
        self.push_count(DigestCount(spec.columns.len()));
        for col in &spec.columns {
            self.push_text(DigestText(col.column_name.0.as_ref()));
            self.push_hash(&col.cell_type);
            self.push_hash(&col.nullability);
        }
    }

    /// Feed any `Hash` IR value directly into the SHA-256 stream without heap formatting.
    fn push_hash<T: Hash + ?Sized>(&mut self, value: &T) {
        value.hash(self);
    }

    /// Append one [`ProviderCapabilities`] using explicit canonical little-endian framing.
    fn push_capabilities(&mut self, caps: &ProviderCapabilities) {
        self.push_hash(&caps.supported_properties);
        self.push_hash(&caps.token_properties);
        self.write_u8(match caps.static_name_raw_bytes {
            RawNameNormalization::Normalized => 0_u8,
            RawNameNormalization::VerbatimOrBackslashEscaped => 1_u8,
        });
        self.write_u8(match caps.string_decoded_source {
            StringDecodedSource::LocalSpan => 0_u8,
            StringDecodedSource::AliasResolved => 1_u8,
        });
        self.push_hash(&caps.multi_valued_fields);
        self.write_u8(match caps.escape_introducers {
            EscapeIntroducers::None => 0_u8,
            EscapeIntroducers::UnicodeEscapeOnly => 1_u8,
            EscapeIntroducers::HexUnicodeOrLineJoin => 2_u8,
            EscapeIntroducers::Backslash => 3_u8,
            EscapeIntroducers::BackslashAndAmpersand => 4_u8,
            EscapeIntroducers::DoubledQuote => 5_u8,
        });
        self.write_u8(match caps.binding_target_source {
            BindingTargetSource::Verbatim => 0_u8,
            BindingTargetSource::MayBeSynthetic => 1_u8,
        });
        self.write_u8(match caps.scoped_directives {
            DirectiveSupport::Unsupported => 0_u8,
            DirectiveSupport::ScopedAttributes => 1_u8,
        });
        self.write_u8(match caps.binding_root_axis {
            BindingRootSupport::Unsupported => 0_u8,
            BindingRootSupport::Supported => 1_u8,
        });
    }

    /// Append provider identity, vocabulary, and capability bitset into the digest.
    fn push_provider_meta(&mut self, meta: &ProviderCompileMeta) {
        self.push_text(DigestText(meta.adapter_id.0.as_ref()));
        self.push_text(DigestText(meta.provider_identity.0.as_ref()));
        self.push_count(DigestCount(meta.vocab.node_kinds.0));
        self.push_count(DigestCount(meta.vocab.roots.len()));
        for root in &meta.vocab.roots {
            self.push_text(DigestText(root.0));
        }
        self.push_count(DigestCount(meta.vocab.kinds.0.len()));
        for kind in &meta.vocab.kinds.0 {
            self.push_text(DigestText(kind.0));
        }
        self.push_count(DigestCount(meta.vocab.fields.0.len()));
        for field in &meta.vocab.fields.0 {
            self.push_text(DigestText(field.0));
        }
        self.push_count(DigestCount(meta.vocab.fixed.0.len()));
        for fixed in &meta.vocab.fixed.0 {
            self.push_text(DigestText(fixed.0));
        }
        self.push_count(DigestCount(meta.vocab.grammar.len()));
        for rule in &meta.vocab.grammar {
            self.push_grammar_rule(rule);
        }
        self.push_capabilities(&meta.capabilities);
    }

    /// Finalize into a 32-byte [`DigestBytes`].
    fn finish(self) -> DigestBytes {
        DigestBytes(self.hasher.finalize().into())
    }
}

impl Hasher for FingerprintHasher {
    fn finish(&self) -> u64 {
        0_u64
    }
    fn write(&mut self, bytes: &[u8]) {
        self.push_count(DigestCount(bytes.len()));
        self.hasher.update(bytes);
    }
    fn write_u8(&mut self, value: u8) {
        self.hasher.update([value]);
    }
    fn write_u16(&mut self, value: u16) {
        self.hasher.update(value.to_le_bytes());
    }
    fn write_u32(&mut self, value: u32) {
        self.hasher.update(value.to_le_bytes());
    }
    fn write_u64(&mut self, value: u64) {
        self.hasher.update(value.to_le_bytes());
    }
    fn write_u128(&mut self, value: u128) {
        self.hasher.update(value.to_le_bytes());
    }
    fn write_usize(&mut self, value: usize) {
        let wide = match u64::try_from(value) {
            Ok(converted) => converted,
            Err(_) => u64::MAX,
        };
        self.hasher.update(wide.to_le_bytes());
    }
    fn write_i8(&mut self, value: i8) {
        self.hasher.update(value.to_le_bytes());
    }
    fn write_i16(&mut self, value: i16) {
        self.hasher.update(value.to_le_bytes());
    }
    fn write_i32(&mut self, value: i32) {
        self.hasher.update(value.to_le_bytes());
    }
    fn write_i64(&mut self, value: i64) {
        self.hasher.update(value.to_le_bytes());
    }
    fn write_i128(&mut self, value: i128) {
        self.hasher.update(value.to_le_bytes());
    }
    fn write_isize(&mut self, value: isize) {
        let wide = match i64::try_from(value) {
            Ok(converted) => converted,
            Err(_) => i64::MAX,
        };
        self.hasher.update(wide.to_le_bytes());
    }
}

/// Derive a deterministic SHA-256 contract digest from `meta`'s identity, vocabulary, and capabilities.
fn compute_provider_contract(meta: &ProviderCompileMeta) -> DigestBytes {
    let mut hasher = FingerprintHasher::start(DigestDomain(PROVIDER_CONTRACT_DOMAIN));
    hasher.push_provider_meta(meta);
    hasher.finish()
}

/// Convert `meta` into [`PreparedVocabulary`] for RyoQL planning.
fn build_kind_vocabulary(meta: &ProviderCompileMeta) -> Result<PreparedVocabulary, CompileError> {
    if meta.vocab.node_kinds.0 > meta.vocab.kinds.0.len() {
        return Err(CompileError::InvalidVocabulary);
    }
    let vocab = KindVocabulary {
        grammar: meta.vocab.grammar.clone(),
        roots: meta
            .vocab
            .roots
            .iter()
            .map(|word| KindWord::from(String::from(word.0)))
            .collect(),
        language: LanguageName::from(String::from(meta.adapter_id.0.as_ref())),
        kinds: meta
            .vocab
            .kinds
            .0
            .iter()
            .map(|word| KindWord::from(String::from(word.0)))
            .collect(),
        fields: meta
            .vocab
            .fields
            .0
            .iter()
            .map(|word| FieldWord::from(String::from(word.0)))
            .collect(),
        fixed: meta
            .vocab
            .fixed
            .0
            .iter()
            .map(|word| FixedName::from(String::from(word.0)))
            .collect(),
    };
    Ok(PreparedVocabulary {
        vocab,
        node_count: meta.vocab.node_kinds,
    })
}

/// Validate hosted schemas and convert them into planner [`RelationSchema`]s plus `files`.
fn build_planner_schemas(
    expected_hosted: &[ExpectedHostedSpec],
    builtin_files: &BuiltinFilesSchemaNames,
) -> Result<Vec<RelationSchema>, CompileError> {
    let mut seen_relations: BTreeSet<SchemaNameKey<'_>> = BTreeSet::new();
    let mut seen_cols: BTreeSet<SchemaNameKey<'_>> = BTreeSet::new();
    let mut planner_out = Vec::with_capacity(expected_hosted.len().saturating_add(1_usize));
    let reserved_name = builtin_files.relation_name.0.as_ref();
    for spec in expected_hosted {
        let name = spec.relation_name.0.as_ref();
        if name.trim().is_empty() {
            return Err(CompileError::InvalidHostedRelation);
        }
        if name == reserved_name {
            return Err(CompileError::ReservedRelationName);
        }
        if !seen_relations.insert(SchemaNameKey(name)) {
            return Err(CompileError::DuplicateRelationName);
        }
        seen_cols.clear();
        let columns: Result<Vec<RelationColumnSchema>, CompileError> = spec
            .columns
            .iter()
            .map(|col| {
                let col_name = col.column_name.0.as_ref();
                let valid_null = matches!(
                    col.nullability,
                    HostedNullability::NonNull | HostedNullability::Nullable
                );
                if col_name.trim().is_empty()
                    || !valid_null
                    || !seen_cols.insert(SchemaNameKey(col_name))
                {
                    return Err(CompileError::InvalidHostedRelation);
                }
                Ok(RelationColumnSchema {
                    name: WordText::from(col_name),
                    cell_type: col.cell_type,
                })
            })
            .collect();
        planner_out.push(RelationSchema {
            name: WordText::from(name),
            columns: columns?,
        });
    }
    planner_out.push(RelationSchema {
        name: WordText::from(reserved_name),
        columns: vec![
            RelationColumnSchema {
                name: WordText::from(builtin_files.path_col.0.as_ref()),
                cell_type: CompareCellType::File,
            },
            RelationColumnSchema {
                name: WordText::from(builtin_files.lines_col.0.as_ref()),
                cell_type: CompareCellType::Number,
            },
            RelationColumnSchema {
                name: WordText::from(builtin_files.bytes_col.0.as_ref()),
                cell_type: CompareCellType::Number,
            },
        ],
    });
    Ok(planner_out)
}

/// Stateful accumulator merging Stage-1 and Stage-2 plans across a multi-rule pack.
struct MultiPackAccumulator {
    /// Stage-1 ordinary match plans.
    match_plans: Vec<MatchPlan>,
    /// Original pack rule ordinals for `match_plans`.
    match_rule_ordinals: Vec<CompileRuleOrdinal>,
    /// Merged Stage-1 extraction clauses.
    extract_clauses: Vec<ExtractClause>,
    /// Merged Stage-1 extraction schemas keyed by relation name.
    extract_schemas: BTreeMap<OwnedRelationKey, RelationSchema>,
    /// Stage-2 comparison plans.
    compare_plans: Vec<ComparePlan>,
    /// Original pack rule ordinals for `compare_plans`.
    compare_rule_ordinals: Vec<CompileRuleOrdinal>,
}

impl MultiPackAccumulator {
    /// Allocate an accumulator pre-sized for `rule_count` rules.
    fn with_capacity(rule_count: CompiledRuleCount) -> Self {
        Self {
            match_plans: Vec::with_capacity(rule_count.0),
            match_rule_ordinals: Vec::with_capacity(rule_count.0),
            extract_clauses: Vec::new(),
            extract_schemas: BTreeMap::new(),
            compare_plans: Vec::with_capacity(rule_count.0),
            compare_rule_ordinals: Vec::with_capacity(rule_count.0),
        }
    }

    /// Absorb one rule's lowered [`QueryPlan`] while enforcing relation schema uniqueness.
    fn absorb_rule(
        &mut self,
        rule_ordinal: CompileRuleOrdinal,
        qplan: QueryPlan,
        hosted_names: &BTreeSet<SchemaNameKey<'_>>,
        reserved_name: SchemaNameKey<'_>,
    ) -> Result<(), CompileError> {
        if let StageOneMatch::Present(plan) = qplan.match_plan {
            self.match_plans.push(*plan);
            self.match_rule_ordinals.push(rule_ordinal);
        }
        if !qplan.extract_plan.clauses.is_empty() {
            self.extract_clauses.extend(qplan.extract_plan.clauses);
            for schema in qplan.extract_plan.schemas {
                let rel_name = schema.name.as_ref();
                if rel_name == reserved_name.0 {
                    return Err(CompileError::ReservedRelationName);
                }
                if hosted_names.get(&SchemaNameKey(rel_name)).is_some() {
                    return Err(CompileError::DuplicateRelationName);
                }
                let owned_key = OwnedRelationKey(Box::from(rel_name));
                if let Some(existing) = self.extract_schemas.get(&owned_key) {
                    if existing != &schema {
                        return Err(CompileError::ConflictingExtractSchema);
                    }
                } else {
                    drop(self.extract_schemas.insert(owned_key, schema));
                }
            }
        }
        if !qplan.compare_plan.clauses.is_empty() {
            self.compare_plans.push(qplan.compare_plan);
            self.compare_rule_ordinals.push(rule_ordinal);
        }
        Ok(())
    }
}

/// Application service compiling RyoQL packs and plans against a bound provider's metadata.
pub(super) struct CompileService<E: CompileEnv> {
    /// Static provider vocabulary, capabilities, and identity metadata.
    meta: ProviderCompileMeta,
    /// Deterministic SHA-256 digest of the bound provider's contract computed at construction.
    contract_digest: DigestBytes,
    /// Injected Stage-1 pattern planner port.
    pattern_plan: E::PatternPlan,
    /// Injected multi-stage query planner port.
    compare_plan: E::ComparePlan,
    /// Injected Stage-1 physical direct-match compiler port.
    compiler: E::Compiler,
    /// Injected Stage-2 physical extract and compare compiler port.
    compare: E::Compare,
    /// Performance instrumentation recorder.
    instruments: E::Instruments,
}

impl<E: CompileEnv> CompileService<E> {
    /// Construct [`CompileService`] with static provider metadata, compilers, and instrumentation.
    pub(super) fn new(
        meta: ProviderCompileMeta,
        pattern_plan: E::PatternPlan,
        compare_plan: E::ComparePlan,
        compiler: E::Compiler,
        compare: E::Compare,
        instruments: E::Instruments,
    ) -> Self {
        let contract_digest = compute_provider_contract(&meta);
        Self {
            meta,
            contract_digest,
            pattern_plan,
            compare_plan,
            compiler,
            compare,
            instruments,
        }
    }

    /// Reject empty or whitespace-only provider identity to preserve warm-cache isolation.
    fn require_provider_identity(&self) -> Result<(), CompileError> {
        if self.meta.provider_identity.0.trim().is_empty() {
            return Err(CompileError::EmptyProviderIdentity);
        }
        Ok(())
    }

    /// Compile validated Stage-1 plans into a physical program and derived fingerprint.
    fn compile_stage_one_plans_inner(
        &self,
        input: CompileStageOnePlansInput,
    ) -> Result<CompiledStageOneData, CompileError> {
        self.require_provider_identity()?;
        let program = self.compiler.compile_with_capabilities(
            &self.meta.vocab.grammar,
            self.meta.capabilities,
            &input.plans,
        )?;
        let rule_count = CompiledRuleCount(program.profile.rules.0);
        let clause_count = CompiledClauseCount(program.profile.clauses.0);
        let mut hasher = FingerprintHasher::start(DigestDomain(STAGE_ONE_DOMAIN));
        hasher.push_provider_meta(&self.meta);
        hasher.push_count(DigestCount(rule_count.0));
        hasher.push_count(DigestCount(clause_count.0));
        hasher.push_count(DigestCount(input.rule_names.len()));
        for name in &input.rule_names {
            hasher.push_text(DigestText(name.0.as_ref()));
        }
        hasher.push_count(DigestCount(input.settings.len()));
        for setting in &input.settings {
            hasher.push_text(DigestText(setting.setting_key.0.as_ref()));
            hasher.push_text(DigestText(setting.setting_value.0.as_ref()));
        }
        hasher.push_count(DigestCount(input.plans.len()));
        for plan in &input.plans {
            hasher.push_hash(plan);
        }
        let fingerprint = hasher.finish();
        let kind_names: Box<[CompiledKindName]> = self
            .meta
            .vocab
            .kinds
            .0
            .iter()
            .map(|kind| CompiledKindName(Box::from(kind.0)))
            .collect();
        let kind_count = CompiledKindCount(self.meta.vocab.kinds.0.len());
        Ok(CompiledStageOneData {
            program,
            fingerprint,
            provider_contract: self.contract_digest,
            rule_count,
            kind_count,
            kind_names,
        })
    }

    /// Compile validated Stage-1/Stage-2 plans into physical programs and a multi-stage fingerprint.
    fn compile_multi_plans_inner(
        &self,
        input: CompileMultiPlansInput,
    ) -> Result<CompiledMultiFileData, CompileError> {
        self.require_provider_identity()?;
        if input.match_rule_ordinals.len() != input.match_plans.len()
            || input.compare_rule_ordinals.len() != input.compare_plans.len()
        {
            return Err(CompileError::RuleOrdinalMismatch);
        }
        let empty_program = self.compiler.compile_with_capabilities(
            &self.meta.vocab.grammar,
            self.meta.capabilities,
            &[],
        )?;
        let stage_one_match = if input.match_plans.is_empty() {
            CompiledStageOneMatch::Absent
        } else {
            CompiledStageOneMatch::Present(Box::new(self.compiler.compile_with_capabilities(
                &self.meta.vocab.grammar,
                self.meta.capabilities,
                &input.match_plans,
            )?))
        };
        let extract_clause_count = CompiledClauseCount(input.extract_plan.clauses.len());
        let extract = self.compare.compile_extract_with_capabilities(
            &self.meta.vocab.grammar,
            self.meta.capabilities,
            &input.extract_plan,
        )?;
        let compare = if input.compare_plans.is_empty() {
            self.compare.compile(&[])?
        } else {
            self.compare.compile(&input.compare_plans)?
        };
        let compare_clause_count = CompiledClauseCount(self.compare.clause_count(&compare).0);
        let (rule_count, clause_count) = match &stage_one_match {
            CompiledStageOneMatch::Absent => {
                (CompiledRuleCount(0_usize), CompiledClauseCount(0_usize))
            }
            CompiledStageOneMatch::Present(prog) => (
                CompiledRuleCount(prog.profile.rules.0),
                CompiledClauseCount(prog.profile.clauses.0),
            ),
        };
        if rule_count.0 != input.match_rule_ordinals.len() {
            return Err(CompileError::RuleOrdinalMismatch);
        }
        let mut hasher = FingerprintHasher::start(DigestDomain(MULTI_FILE_DOMAIN));
        hasher.push_provider_meta(&self.meta);
        hasher.push_count(DigestCount(rule_count.0));
        hasher.push_count(DigestCount(clause_count.0));
        hasher.push_count(DigestCount(input.match_plans.len()));
        for plan in &input.match_plans {
            hasher.push_hash(plan);
        }
        hasher.push_count(DigestCount(input.match_rule_ordinals.len()));
        for ordinal in &input.match_rule_ordinals {
            hasher.push_count(DigestCount(ordinal.0));
        }
        hasher.push_hash(&input.extract_plan);
        hasher.push_count(DigestCount(input.compare_plans.len()));
        for plan in &input.compare_plans {
            hasher.push_hash(plan);
        }
        hasher.push_count(DigestCount(input.compare_rule_ordinals.len()));
        for ordinal in &input.compare_rule_ordinals {
            hasher.push_count(DigestCount(ordinal.0));
        }
        hasher.push_count(DigestCount(input.expected_hosted.len()));
        for spec in &input.expected_hosted {
            hasher.push_hosted_spec(spec);
        }
        let fingerprint = hasher.finish();
        Ok(CompiledMultiFileData {
            stage_one_match,
            match_rule_ordinals: input.match_rule_ordinals.into_boxed_slice(),
            empty_program,
            extract,
            compare,
            compare_rule_ordinals: input.compare_rule_ordinals.into_boxed_slice(),
            expected_hosted: input.expected_hosted,
            fingerprint,
            provider_contract: self.contract_digest,
            extract_clause_count,
            compare_clause_count,
        })
    }
}

impl<E: CompileEnv> CompileServicePort for CompileService<E> {
    fn provider_contract(&self) -> DigestBytes {
        self.contract_digest
    }
    fn compile_stage_one(
        &self,
        input: CompileStageOneInput,
    ) -> Result<CompiledStageOneData, CompileError> {
        self.instruments
            .measure(PointName::from(CompilePoint::Compile), || {
                if input.rules.is_empty() {
                    return Err(CompileError::EmptyRulePack);
                }
                self.require_provider_identity()?;
                let prepared = build_kind_vocabulary(&self.meta)?;
                let mut plans = Vec::with_capacity(input.rules.len());
                let mut rule_names = Vec::with_capacity(input.rules.len());
                for rule in input.rules {
                    if rule.rule_name.0.trim().is_empty() || rule.rule_source.0.trim().is_empty() {
                        return Err(CompileError::BlankRule);
                    }
                    let plan = self
                        .pattern_plan
                        .lower_with_capabilities(
                            rule.rule_source.0.as_ref().into(),
                            &prepared.vocab,
                            prepared.node_count,
                            self.meta.capabilities,
                        )
                        .map_err(|_| CompileError::PatternPlanFailed)?;
                    plans.push(plan);
                    rule_names.push(rule.rule_name);
                }
                let mut settings = input.settings;
                settings.extend(self.meta.module_settings.iter().cloned());
                self.compile_stage_one_plans_inner(CompileStageOnePlansInput {
                    rule_names,
                    settings,
                    plans,
                })
            })
    }

    fn compile_stage_one_plans(
        &self,
        input: CompileStageOnePlansInput,
    ) -> Result<CompiledStageOneData, CompileError> {
        self.instruments
            .measure(PointName::from(CompilePoint::Compile), || {
                self.compile_stage_one_plans_inner(input)
            })
    }

    fn compile_multi_pack(
        &self,
        input: CompileMultiPackInput,
    ) -> Result<CompiledMultiFileData, CompileError> {
        self.instruments
            .measure(PointName::from(CompilePoint::Compile), || {
                if input.rules.is_empty() {
                    return Err(CompileError::EmptyRulePack);
                }
                self.require_provider_identity()?;
                let prepared = build_kind_vocabulary(&self.meta)?;
                let planner_schemas =
                    build_planner_schemas(&input.expected_hosted, &self.meta.builtin_files)?;
                let reserved = self.meta.builtin_files.relation_name.0.as_ref();
                let hosted_names: BTreeSet<SchemaNameKey<'_>> = planner_schemas
                    .iter()
                    .filter(|schema| schema.name.as_ref() != reserved)
                    .map(|schema| SchemaNameKey(schema.name.as_ref()))
                    .collect();
                let mut accum =
                    MultiPackAccumulator::with_capacity(CompiledRuleCount(input.rules.len()));
                for (rule_idx, rule) in input.rules.into_iter().enumerate() {
                    if rule.rule_name.0.trim().is_empty() || rule.rule_source.0.trim().is_empty() {
                        return Err(CompileError::BlankRule);
                    }
                    let qplan = self
                        .compare_plan
                        .plan_query_with_capabilities(
                            rule.rule_source.0.as_ref().into(),
                            &prepared.vocab,
                            prepared.node_count,
                            &planner_schemas,
                            &rule.bindings,
                            self.meta.capabilities,
                        )
                        .map_err(|_| CompileError::ComparePlanFailed)?;
                    accum.absorb_rule(
                        CompileRuleOrdinal(rule_idx),
                        qplan,
                        &hosted_names,
                        SchemaNameKey(reserved),
                    )?;
                }
                let mut extract_plan = ExtractPlan::empty();
                extract_plan.clauses = accum.extract_clauses;
                extract_plan.schemas = accum.extract_schemas.into_values().collect();
                self.compile_multi_plans_inner(CompileMultiPlansInput {
                    match_plans: accum.match_plans,
                    match_rule_ordinals: accum.match_rule_ordinals,
                    extract_plan,
                    compare_plans: accum.compare_plans,
                    compare_rule_ordinals: accum.compare_rule_ordinals,
                    expected_hosted: input.expected_hosted,
                })
            })
    }

    fn compile_multi_plans(
        &self,
        input: CompileMultiPlansInput,
    ) -> Result<CompiledMultiFileData, CompileError> {
        self.instruments
            .measure(PointName::from(CompilePoint::Compile), || {
                self.compile_multi_plans_inner(input)
            })
    }

    fn compile_query_plan(
        &self,
        input: CompileQueryPlanInput,
    ) -> Result<CompiledMultiFileData, CompileError> {
        let (match_plans, match_rule_ordinals) = match input.query_plan.match_plan {
            StageOneMatch::Absent => (Vec::new(), Vec::new()),
            StageOneMatch::Present(plan) => (vec![*plan], vec![CompileRuleOrdinal(0_usize)]),
        };
        let (compare_plans, compare_rule_ordinals) =
            if input.query_plan.compare_plan.clauses.is_empty() {
                (Vec::new(), Vec::new())
            } else {
                (
                    vec![input.query_plan.compare_plan],
                    vec![CompileRuleOrdinal(0_usize)],
                )
            };
        self.compile_multi_plans(CompileMultiPlansInput {
            match_plans,
            match_rule_ordinals,
            extract_plan: input.query_plan.extract_plan,
            compare_plans,
            compare_rule_ordinals,
            expected_hosted: input.expected_hosted,
        })
    }
}
