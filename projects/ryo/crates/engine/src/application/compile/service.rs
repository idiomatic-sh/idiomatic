// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive compilation service temporarily hosting both typed QuerySpec and legacy RyoQL compilation until PR 5 deletes RyoQL.
//! Application service compiling Stage-1 rule packs and 2-stage multi-file queries.

use super::constants::{MULTI_FILE_DOMAIN, PROVIDER_CONTRACT_DOMAIN, STAGE_ONE_DOMAIN};
use super::errors::CompileError;
use super::interface::CompileServicePort;
use super::types::{
    BuiltinFilesSchemaNames, CompileMultiBuiltInput, CompileMultiPackInput, CompileMultiPlansInput,
    CompilePoint, CompileQueryPlanInput, CompileRuleOrdinal, CompileStageOneBuiltInput,
    CompileStageOneInput, CompileStageOnePlansInput, CompiledClauseCount, CompiledKindCount,
    CompiledKindName, CompiledMultiFileData, CompiledRuleCount, CompiledStageOneData,
    CompiledStageOneMatch, DigestBytes, ExpectedHostedSpec, HostedNullability, ProviderCompileMeta,
};
use crate::domain::compare_digest::types::{
    CapabilityAtoms, ComparePlanAtoms, ExtractPlanAtoms, GrammarAtoms,
};
use crate::domain::match_digest::types::{
    CanonicalAtom, CanonicalAtomStream, CanonicalByte, CanonicalBytes, CanonicalCount,
    CanonicalI64, CanonicalText, CanonicalU16, CanonicalU32, CanonicalU64,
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
use ryo_plan::query_builder::interface::QueryBuilderServicePort;
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName,
};
use ryo_relations::table::types::Count;
use ryo_ryoql::query_tokens::types::WordText;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Collaborator environment required by [`CompileService`].
pub(super) trait CompileEnv: Send + Sync {
    /// Stage-1 pattern planner port.
    type PatternPlan: PatternPlanServicePort + Send + Sync;
    /// Multi-stage query planner port.
    type ComparePlan: ComparePlanServicePort + Send + Sync;
    /// Typed query builder port.
    type QueryBuilder: QueryBuilderServicePort + Send + Sync;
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

/// Nominal domain tag passed when initializing [`CanonicalEncoder`].
#[derive(Clone, Copy)]
struct DigestDomain(&'static [u8]);

/// Domain-separated canonical SHA-256 encoder with strictly fixed-width little-endian framing.
struct CanonicalEncoder {
    /// Running SHA-256 state.
    hasher: Sha256,
}

impl CanonicalEncoder {
    /// Start a new canonical digest tagged with `domain`.
    fn start(domain: DigestDomain) -> Self {
        let mut encoder = Self {
            hasher: Sha256::new(),
        };
        encoder.write_len_prefixed_bytes(CanonicalBytes(domain.0));
        encoder
    }

    /// Append one canonical unsigned 8-bit integer.
    fn write_u8(&mut self, value: CanonicalByte) {
        self.hasher.update([value.0]);
    }

    /// Append one canonical little-endian unsigned 16-bit integer.
    fn write_u16_le(&mut self, value: CanonicalU16) {
        self.hasher.update(value.0.to_le_bytes());
    }

    /// Append one canonical little-endian unsigned 32-bit integer.
    fn write_u32_le(&mut self, value: CanonicalU32) {
        self.hasher.update(value.0.to_le_bytes());
    }

    /// Append one canonical little-endian unsigned 64-bit integer.
    fn write_u64_le(&mut self, value: CanonicalU64) {
        self.hasher.update(value.0.to_le_bytes());
    }

    /// Append one canonical little-endian signed 64-bit integer.
    fn write_i64_le(&mut self, value: CanonicalI64) {
        self.hasher.update(value.0.to_le_bytes());
    }

    /// Append one length-prefixed byte slice using an 8-byte little-endian length prefix.
    fn write_len_prefixed_bytes(&mut self, bytes: CanonicalBytes<'_>) {
        let wide = CanonicalU64::from(CanonicalCount(bytes.0.len()));
        self.hasher.update(wide.0.to_le_bytes());
        self.hasher.update(bytes.0);
    }

    /// Append one length-prefixed UTF-8 string using an 8-byte little-endian byte length prefix.
    fn write_len_prefixed_str(&mut self, text: CanonicalText<'_>) {
        let bytes = text.0.as_bytes();
        let wide = CanonicalU64::from(CanonicalCount(bytes.len()));
        self.hasher.update(wide.0.to_le_bytes());
        self.hasher.update(bytes);
    }

    /// Stream every projected [`CanonicalAtom`] through explicit fixed-width little-endian methods.
    fn write_atoms(&mut self, atoms: &[CanonicalAtom<'_>]) {
        for &atom in atoms {
            match atom {
                CanonicalAtom::Byte(v) => self.write_u8(v),
                CanonicalAtom::U16(v) => self.write_u16_le(v),
                CanonicalAtom::U32(v) => self.write_u32_le(v),
                CanonicalAtom::U64(v) => self.write_u64_le(v),
                CanonicalAtom::I64(v) => self.write_i64_le(v),
                CanonicalAtom::Text(s) => self.write_len_prefixed_str(s),
            }
        }
    }

    /// Append one expected hosted relation schema with explicit column framing.
    fn write_hosted_spec(&mut self, spec: &ExpectedHostedSpec) {
        self.write_len_prefixed_str(CanonicalText(spec.relation_name.0.as_ref()));
        self.write_u64_le(CanonicalU64::from(CanonicalCount(spec.columns.len())));
        for col in &spec.columns {
            self.write_len_prefixed_str(CanonicalText(col.column_name.0.as_ref()));
            self.write_u8(CanonicalByte::from(col.cell_type));
            self.write_u8(CanonicalByte(match col.nullability {
                HostedNullability::NonNull => 0_u8,
                HostedNullability::Nullable => 1_u8,
            }));
        }
    }

    /// Append provider identity, vocabulary, and capability bitsets into the digest.
    fn write_provider_meta(&mut self, meta: &ProviderCompileMeta) {
        self.write_len_prefixed_str(CanonicalText(meta.adapter_id.0.as_ref()));
        self.write_len_prefixed_str(CanonicalText(meta.provider_identity.0.as_ref()));
        self.write_u64_le(CanonicalU64::from(CanonicalCount(meta.vocab.node_kinds.0)));
        self.write_u64_le(CanonicalU64::from(CanonicalCount(meta.vocab.roots.len())));
        for root in &meta.vocab.roots {
            self.write_len_prefixed_str(CanonicalText(root.0));
        }
        self.write_u64_le(CanonicalU64::from(CanonicalCount(meta.vocab.kinds.0.len())));
        for kind in &meta.vocab.kinds.0 {
            self.write_len_prefixed_str(CanonicalText(kind.0));
        }
        self.write_u64_le(CanonicalU64::from(CanonicalCount(
            meta.vocab.fields.0.len(),
        )));
        for field in &meta.vocab.fields.0 {
            self.write_len_prefixed_str(CanonicalText(field.0));
        }
        self.write_u64_le(CanonicalU64::from(CanonicalCount(meta.vocab.fixed.0.len())));
        for fixed in &meta.vocab.fixed.0 {
            self.write_len_prefixed_str(CanonicalText(fixed.0));
        }
        self.write_u64_le(CanonicalU64::from(CanonicalCount(meta.vocab.grammar.len())));
        for rule in &meta.vocab.grammar {
            self.write_atoms(&GrammarAtoms::from(rule).0);
        }
        self.write_atoms(&CapabilityAtoms::from(&meta.capabilities).0);
    }

    /// Finalize into a 32-byte [`DigestBytes`].
    fn finish(self) -> DigestBytes {
        DigestBytes(self.hasher.finalize().into())
    }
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
    /// Injected typed query builder port.
    query_builder: E::QueryBuilder,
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
        query_builder: E::QueryBuilder,
        compiler: E::Compiler,
        compare: E::Compare,
        instruments: E::Instruments,
    ) -> Self {
        let mut encoder = CanonicalEncoder::start(DigestDomain(PROVIDER_CONTRACT_DOMAIN));
        encoder.write_provider_meta(&meta);
        let contract_digest = encoder.finish();
        Self {
            meta,
            contract_digest,
            pattern_plan,
            compare_plan,
            query_builder,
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
        let mut encoder = CanonicalEncoder::start(DigestDomain(STAGE_ONE_DOMAIN));
        encoder.write_provider_meta(&self.meta);
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(rule_count.0)));
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(clause_count.0)));
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(input.rule_names.len())));
        for name in &input.rule_names {
            encoder.write_len_prefixed_str(CanonicalText(name.0.as_ref()));
        }
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(input.settings.len())));
        for setting in &input.settings {
            encoder.write_len_prefixed_str(CanonicalText(setting.setting_key.0.as_ref()));
            encoder.write_len_prefixed_str(CanonicalText(setting.setting_value.0.as_ref()));
        }
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(input.plans.len())));
        for plan in &input.plans {
            encoder.write_atoms(&CanonicalAtomStream::from(plan).0);
        }
        let fingerprint = encoder.finish();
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
        let mut encoder = CanonicalEncoder::start(DigestDomain(MULTI_FILE_DOMAIN));
        encoder.write_provider_meta(&self.meta);
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(rule_count.0)));
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(clause_count.0)));
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(input.match_plans.len())));
        for plan in &input.match_plans {
            encoder.write_atoms(&CanonicalAtomStream::from(plan).0);
        }
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(
            input.match_rule_ordinals.len(),
        )));
        for ordinal in &input.match_rule_ordinals {
            encoder.write_u64_le(CanonicalU64::from(CanonicalCount(ordinal.0)));
        }
        encoder.write_atoms(&ExtractPlanAtoms::from(&input.extract_plan).0);
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(
            input.compare_plans.len(),
        )));
        for plan in &input.compare_plans {
            encoder.write_atoms(&ComparePlanAtoms::from(plan).0);
        }
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(
            input.compare_rule_ordinals.len(),
        )));
        for ordinal in &input.compare_rule_ordinals {
            encoder.write_u64_le(CanonicalU64::from(CanonicalCount(ordinal.0)));
        }
        encoder.write_u64_le(CanonicalU64::from(CanonicalCount(
            input.expected_hosted.len(),
        )));
        for spec in &input.expected_hosted {
            encoder.write_hosted_spec(spec);
        }
        let fingerprint = encoder.finish();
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

    fn compile_stage_one_built(
        &self,
        input: CompileStageOneBuiltInput,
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
                    if rule.rule_name.0.trim().is_empty() {
                        return Err(CompileError::BlankRule);
                    }
                    let plan = self
                        .query_builder
                        .build_match(
                            &rule.spec,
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

    fn compile_multi_built(
        &self,
        input: CompileMultiBuiltInput,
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
                    if rule.rule_name.0.trim().is_empty() {
                        return Err(CompileError::BlankRule);
                    }
                    let qplan = self
                        .query_builder
                        .build_query(
                            &rule.spec,
                            &prepared.vocab,
                            prepared.node_count,
                            &planner_schemas,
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
}
