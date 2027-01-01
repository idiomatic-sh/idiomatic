//! Application service compiling unified single-language and multi-language query packs.

use super::constants::{MULTI_FILE_DOMAIN, PROVIDER_CONTRACT_DOMAIN, STAGE_ONE_DOMAIN};
use super::errors::CompileError;
use super::interface::CompileServicePort;
use super::types::{
    BuiltinFilesSchemaNames, CompileBuiltPackInput, CompileLanguageIndex, CompileLanguageName,
    CompilePlansPackInput, CompilePoint, CompileRuleName, CompileRuleOrdinal, CompileSetting,
    CompiledClauseCount, CompiledKindCount, CompiledKindName, CompiledLanguageData,
    CompiledPackData, CompiledPackExecution, CompiledRuleCount, CompiledStageOneMatch, DigestBytes,
    DigestDomain, LangPartition, LanguageKey, LoweredLangArtifacts, NamedExcludeTarget,
    OwnedRelationKey, PackPlanStage, PartitionedPack, PreparedLanguage, ProviderCompileMeta,
    RouteError,
};
use crate::domain::compare_digest::types::{
    ComparePlanAtoms, ExtractPlanAtoms, ProviderVocabAtoms, ProviderVocabDigestInput,
};
use crate::domain::match_digest::types::{
    CanonicalAtom, CanonicalBytes, CanonicalCount, CanonicalText, CanonicalU64, MatchWork,
    MatchWorkBuf,
};
use instrumentation::{Instruments, PointName};
use ryo_language::Flag;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort;
use ryo_plan::compare_plan::types::{ExtractPlan, RelationSchema};
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_plan::query_builder::errors::QueryPackBuildError;
use ryo_plan::query_builder::interface::QueryBuilderServicePort;
use ryo_plan::query_builder::schema::{
    ExtractClauseSpec, MatchQueryStage, MultiQuerySpec, QueryClause, QuerySpec, RuleArm, Shape,
};
use ryo_plan::query_builder::types::{LineScope, SelectorLanguage};
use ryo_relations::description::types::GrammarClosure;
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Collaborator environment required by [`CompileService`].
pub(super) trait CompileEnv: Send + Sync {
    type Query: QueryBuilderServicePort + Send + Sync;
    type Compiler: CompilerServicePort + Send + Sync;
    type Compare: CompareServicePort + Send + Sync;
    type Instruments: Instruments + Send + Sync;
}

struct CanonicalEncoder(Sha256);

impl CanonicalEncoder {
    fn start(domain: DigestDomain) -> Self {
        let mut enc = Self(Sha256::new());
        enc.write_bytes(CanonicalBytes(domain.0));
        enc
    }
    fn write_count(&mut self, c: CanonicalCount) {
        self.0.update(CanonicalU64::from(c).0.to_le_bytes());
    }
    fn write_bytes(&mut self, b: CanonicalBytes<'_>) {
        let len = CanonicalU64::from(CanonicalCount(b.0.len())).0;
        self.0.update(len.to_le_bytes());
        self.0.update(b.0);
    }
    fn write_str(&mut self, t: CanonicalText<'_>) {
        let raw = t.0.as_bytes();
        let len = CanonicalU64::from(CanonicalCount(raw.len())).0;
        self.0.update(len.to_le_bytes());
        self.0.update(raw);
    }
    fn write_atoms(&mut self, atoms: &[CanonicalAtom<'_>]) {
        for &atom in atoms {
            match atom {
                CanonicalAtom::Byte(v) => self.0.update([v.0]),
                CanonicalAtom::U16(v) => self.0.update(v.0.to_le_bytes()),
                CanonicalAtom::U32(v) => self.0.update(v.0.to_le_bytes()),
                CanonicalAtom::U64(v) => self.0.update(v.0.to_le_bytes()),
                CanonicalAtom::I64(v) => self.0.update(v.0.to_le_bytes()),
                CanonicalAtom::Text(s) => self.write_str(s),
            }
        }
    }
    fn write_rules_and_settings(&mut self, names: &[CompileRuleName], settings: &[CompileSetting]) {
        self.write_count(CanonicalCount(names.len()));
        for n in names {
            self.write_str(CanonicalText(n.0.as_ref()));
        }
        self.write_count(CanonicalCount(settings.len()));
        for s in settings {
            self.write_str(CanonicalText(s.setting_key.0.as_ref()));
            self.write_str(CanonicalText(s.setting_value.0.as_ref()));
        }
    }
    fn write_provider_meta(&mut self, meta: &ProviderCompileMeta, grammar: &[GrammarClosure]) {
        let atoms = ProviderVocabAtoms::from(ProviderVocabDigestInput {
            language_name: CanonicalText(meta.language_name.0.as_ref()),
            provider_identity: CanonicalText(meta.provider_identity.0.as_ref()),
            vocab: &meta.vocab,
            grammar,
            capabilities: &meta.capabilities,
        });
        self.write_atoms(&atoms.0);
    }
    fn write_match_plans(&mut self, plans: &[MatchPlan]) {
        let mut buf = MatchWorkBuf {
            out: Vec::new(),
            stack: Vec::new(),
        };
        let mut iter = plans.iter();
        loop {
            if let Some(work) = buf.stack.pop() {
                buf += work;
            } else {
                if !buf.out.is_empty() {
                    self.write_atoms(&buf.out);
                    buf.out.clear();
                }
                let Some(plan) = iter.next() else { break };
                buf.stack.push(MatchWork::Plan(plan));
            }
        }
    }
    fn finish(self) -> DigestBytes {
        DigestBytes(self.0.finalize().into())
    }
}

fn map_pack_err(
    ords: &[CompileRuleOrdinal],
    names: &[CompileRuleName],
    err: QueryPackBuildError,
    stage: PackPlanStage,
) -> CompileError {
    let Some(name) = ords.get(err.rule_index.0).and_then(|o| names.get(o.0)) else {
        return CompileError::RuleOrdinalMismatch;
    };
    match stage {
        PackPlanStage::Pattern => CompileError::PatternPlanFailed {
            rule: name.0.clone(),
            detail: Box::new(err),
        },
        PackPlanStage::Compare => CompileError::ComparePlanFailed {
            rule: name.0.clone(),
            detail: Box::new(err),
        },
    }
}

fn resolve_clause_idx(
    index: &BTreeMap<LanguageKey<'_>, CompileLanguageIndex>,
    lang_count: CompiledRuleCount,
    canonical_default: CompileLanguageIndex,
    clause: &QueryClause,
) -> Result<CompileLanguageIndex, RouteError> {
    match &clause.language {
        SelectorLanguage::Named(lang) => index
            .get(&LanguageKey(lang.as_ref()))
            .copied()
            .ok_or_else(|| RouteError::Unknown(CompileLanguageName(Box::from(lang.as_ref())))),
        SelectorLanguage::Default => {
            if lang_count.0 == 1_usize
                || matches!(&clause.root, Shape::File(_))
                || matches!(&clause.root, Shape::Line(line) if line.scope == LineScope::Any)
            {
                Ok(canonical_default)
            } else {
                Err(RouteError::Ambiguous)
            }
        }
    }
}

fn into_compile_error(rule: CompileRuleName, err: RouteError) -> CompileError {
    match err {
        RouteError::Unknown(lang) => CompileError::UnknownLanguage {
            rule: rule.0,
            language: lang.0,
        },
        RouteError::Ambiguous => CompileError::AmbiguousLanguage { rule: rule.0 },
    }
}

struct RulePartitioner<'a> {
    index: BTreeMap<LanguageKey<'a>, CompileLanguageIndex>,
    lang_count: CompiledRuleCount,
    canonical_default: CompileLanguageIndex,
    partitions: Vec<LangPartition>,
    arms_by_lang: Vec<Vec<RuleArm>>,
    has_emit_by_lang: Vec<Flag>,
    default_emits: Vec<RuleArm>,
    default_excludes: Vec<RuleArm>,
    exclude_targets: Vec<CompileLanguageIndex>,
}

impl<'a> RulePartitioner<'a> {
    fn open(languages: &'a [PreparedLanguage]) -> Self {
        let pairs = languages.iter().enumerate().map(|(i, l)| {
            (
                LanguageKey(&l.meta.language_name.0),
                CompileLanguageIndex(i),
            )
        });
        let index: BTreeMap<LanguageKey<'a>, CompileLanguageIndex> = pairs.collect();
        let canonical_default = index
            .first_key_value()
            .map_or(CompileLanguageIndex(0_usize), |(_, &idx)| idx);
        let n = languages.len();
        Self {
            index,
            lang_count: CompiledRuleCount(n),
            canonical_default,
            partitions: (0_usize..n)
                .map(|i| LangPartition::from(CompileLanguageIndex(i)))
                .collect(),
            arms_by_lang: vec![Vec::new(); n],
            has_emit_by_lang: vec![Flag::Lowered; n],
            default_emits: Vec::new(),
            default_excludes: Vec::new(),
            exclude_targets: Vec::with_capacity(n),
        }
    }

    fn route_match_arms(
        &mut self,
        qspec: QuerySpec,
        ordinal: CompileRuleOrdinal,
        compare_count: CompiledClauseCount,
    ) -> Result<(), RouteError> {
        const SCRATCH_RETAIN_CAP: usize = 64_usize;
        self.has_emit_by_lang.fill(Flag::Lowered);
        self.default_emits.clear();
        self.default_emits.shrink_to(SCRATCH_RETAIN_CAP);
        self.default_excludes.clear();
        self.default_excludes.shrink_to(SCRATCH_RETAIN_CAP);
        self.exclude_targets.clear();
        self.exclude_targets.shrink_to(SCRATCH_RETAIN_CAP);
        let (mut has_any_emit, mut named_excl) = (Flag::Lowered, NamedExcludeTarget::None);
        for arm in qspec.arms {
            let (clause, is_emit) = match &arm {
                RuleArm::Emit { clause, .. } => (clause, Flag::Raised),
                RuleArm::Exclude { clause, .. }
                | RuleArm::ExcludeSpan { clause, .. }
                | RuleArm::ExcludeKeyed { clause, .. }
                | RuleArm::ExcludeLine { clause, .. }
                | RuleArm::ExcludeBounds { clause, .. } => (clause, Flag::Lowered),
            };
            let target =
                resolve_clause_idx(&self.index, self.lang_count, self.canonical_default, clause)?;
            if matches!(clause.language, SelectorLanguage::Default) {
                if is_emit == Flag::Raised {
                    self.default_emits.push(arm);
                } else {
                    self.default_excludes.push(arm);
                }
                continue;
            }
            if let Some(bucket) = self.arms_by_lang.get_mut(target.0) {
                bucket.push(arm);
            }
            if is_emit == Flag::Raised {
                has_any_emit = Flag::Raised;
                if let Some(slot) = self.has_emit_by_lang.get_mut(target.0) {
                    *slot = Flag::Raised;
                }
            } else {
                named_excl = match named_excl {
                    NamedExcludeTarget::None => NamedExcludeTarget::Sole(target),
                    NamedExcludeTarget::Sole(p) if p == target => NamedExcludeTarget::Sole(p),
                    NamedExcludeTarget::Sole(_) | NamedExcludeTarget::Multiple => {
                        NamedExcludeTarget::Multiple
                    }
                };
            }
        }
        if !self.default_emits.is_empty() {
            let target = match named_excl {
                NamedExcludeTarget::None => self.canonical_default,
                NamedExcludeTarget::Sole(sole) => sole,
                NamedExcludeTarget::Multiple => return Err(RouteError::Ambiguous),
            };
            if let Some(bucket) = self.arms_by_lang.get_mut(target.0) {
                self.default_emits.extend(bucket.drain(..));
                std::mem::swap(bucket, &mut self.default_emits);
            }
            has_any_emit = Flag::Raised;
            if let Some(slot) = self.has_emit_by_lang.get_mut(target.0) {
                *slot = Flag::Raised;
            }
        }
        if !self.default_excludes.is_empty() {
            self.exclude_targets.extend(
                self.has_emit_by_lang
                    .iter()
                    .enumerate()
                    .filter_map(|(i, f)| (*f == Flag::Raised).then_some(CompileLanguageIndex(i))),
            );
            if self.exclude_targets.is_empty() {
                self.exclude_targets.push(self.canonical_default);
            }
            let excludes = std::mem::take(&mut self.default_excludes);
            for (&idx, batch) in self
                .exclude_targets
                .iter()
                .zip(std::iter::repeat_n(excludes, self.exclude_targets.len()))
            {
                if let Some(bucket) = self.arms_by_lang.get_mut(idx.0) {
                    bucket.extend(batch);
                }
            }
        }
        let has_other_emit = has_any_emit == Flag::Raised || compare_count.0 > 0_usize;
        for (part, (bucket, &has_emit)) in self
            .partitions
            .iter_mut()
            .zip(self.arms_by_lang.iter_mut().zip(&self.has_emit_by_lang))
        {
            if !bucket.is_empty() && (has_emit == Flag::Raised || !has_other_emit) {
                part.match_specs.push(QuerySpec {
                    arms: std::mem::take(bucket),
                });
                part.match_ordinals.push(ordinal);
            } else {
                bucket.clear();
            }
        }
        Ok(())
    }

    fn route_extracts(
        &mut self,
        extracts: &mut Vec<ExtractClauseSpec>,
        ordinal: CompileRuleOrdinal,
    ) -> Result<(), RouteError> {
        for extract in extracts.drain(..) {
            let t = resolve_clause_idx(
                &self.index,
                self.lang_count,
                self.canonical_default,
                &extract.clause,
            )?;
            if let Some(part) = self.partitions.get_mut(t.0) {
                part.extracts.push(extract);
                part.extract_ordinals.push(ordinal);
            }
        }
        Ok(())
    }
}

fn merge_compare_schemas(
    lang_artifacts: &[LoweredLangArtifacts],
    builtin_schema: RelationSchema,
) -> Result<Vec<RelationSchema>, CompileError> {
    let mut shared: BTreeMap<OwnedRelationKey, &RelationSchema> = BTreeMap::new();
    for schema in lang_artifacts
        .iter()
        .flat_map(|a| a.extract_plan.schemas.iter())
    {
        let key = OwnedRelationKey(Box::from(schema.name.as_ref()));
        match shared.get(&key) {
            Some(&existing) if existing != schema => {
                return Err(CompileError::ConflictingExtractSchema);
            }
            Some(_) => {}
            None => drop(shared.insert(key, schema)),
        }
    }
    let mut schemas: Vec<RelationSchema> = shared.into_values().cloned().collect();
    schemas.push(builtin_schema);
    Ok(schemas)
}

/// Application service compiling unified single-language and multi-language query packs.
pub(super) struct CompileService<E: CompileEnv> {
    languages: Box<[PreparedLanguage]>,
    builtin_files: BuiltinFilesSchemaNames,
    contract_digest: DigestBytes,
    query_builder: E::Query,
    compiler: E::Compiler,
    compare: E::Compare,
    instruments: E::Instruments,
}

impl<E: CompileEnv> CompileService<E> {
    pub(super) fn new(
        languages: Vec<ProviderCompileMeta>,
        builtin_files: BuiltinFilesSchemaNames,
        query_builder: E::Query,
        compiler: E::Compiler,
        compare: E::Compare,
        instruments: E::Instruments,
    ) -> Self {
        let prepared: Box<[PreparedLanguage]> =
            languages.into_iter().map(PreparedLanguage::from).collect();
        let mut encoder = CanonicalEncoder::start(DigestDomain(PROVIDER_CONTRACT_DOMAIN));
        encoder.write_count(CanonicalCount(prepared.len()));
        prepared
            .iter()
            .for_each(|l| encoder.write_provider_meta(&l.meta, l.vocab.grammar.as_slice()));
        Self {
            languages: prepared,
            builtin_files,
            contract_digest: encoder.finish(),
            query_builder,
            compiler,
            compare,
            instruments,
        }
    }

    fn validate_languages(&self) -> Result<(), CompileError> {
        if self.languages.is_empty() {
            return Err(CompileError::EmptyLanguages);
        }
        let mut seen: BTreeSet<LanguageKey<'_>> = BTreeSet::new();
        for lang in &self.languages {
            if lang.meta.provider_identity.0.trim().is_empty() {
                return Err(CompileError::EmptyProviderIdentity);
            }
            let name = lang.meta.language_name.0.as_ref();
            if name.trim().is_empty() || !seen.insert(LanguageKey(name)) {
                return Err(CompileError::DuplicateLanguageName);
            }
            if lang.node_count.0 > lang.meta.vocab.kinds.0.len() {
                return Err(CompileError::InvalidVocabulary);
            }
        }
        Ok(())
    }

    fn compile_single_file_plans(
        &self,
        rule_names: &[CompileRuleName],
        settings: &[CompileSetting],
        plans: &[MatchPlan],
    ) -> Result<CompiledPackData, CompileError> {
        self.validate_languages()?;
        let lang = self.languages.first().ok_or(CompileError::EmptyLanguages)?;
        let grammar = lang.vocab.grammar.as_slice();
        let program =
            self.compiler
                .compile_with_capabilities(grammar, lang.meta.capabilities, plans)?;
        let (rule_count, clause_count) = (
            CompiledRuleCount(program.profile.rules.0),
            CompiledClauseCount(program.profile.clauses.0),
        );
        let mut enc = CanonicalEncoder::start(DigestDomain(STAGE_ONE_DOMAIN));
        enc.write_provider_meta(&lang.meta, grammar);
        enc.write_count(CanonicalCount(rule_count.0));
        enc.write_count(CanonicalCount(clause_count.0));
        enc.write_rules_and_settings(rule_names, settings);
        enc.write_count(CanonicalCount(plans.len()));
        enc.write_match_plans(plans);
        let zero = CompiledClauseCount(0_usize);
        Ok(CompiledPackData {
            execution: CompiledPackExecution::SingleFile {
                program: Box::new(program),
                kind_names: Box::<[CompiledKindName]>::from(lang),
            },
            fingerprint: enc.finish(),
            provider_contract: self.contract_digest,
            rule_count,
            kind_count: CompiledKindCount(lang.meta.vocab.kinds.0.len()),
            extract_clause_count: zero,
            compare_clause_count: zero,
        })
    }

    fn partition_rules(
        &self,
        input: CompileBuiltPackInput,
    ) -> Result<PartitionedPack, CompileError> {
        let cap = input.rules.len();
        let mut partitioner = RulePartitioner::open(&self.languages);
        let (mut rule_names, mut compare_specs, mut compare_ordinals) = (
            Vec::with_capacity(cap),
            Vec::with_capacity(cap),
            Vec::with_capacity(cap),
        );
        for (rule_idx, rule) in input.rules.into_iter().enumerate() {
            if rule.rule_name.0.trim().is_empty() {
                return Err(CompileError::BlankRule);
            }
            let (ordinal, mut spec) = (CompileRuleOrdinal(rule_idx), rule.spec);
            if matches!(spec.match_query, MatchQueryStage::Absent)
                && spec.extracts.is_empty()
                && spec.compares.is_empty()
            {
                rule_names.push(rule.rule_name);
                compare_specs.push(spec);
                compare_ordinals.push(ordinal);
                continue;
            }
            let cmp_len = CompiledClauseCount(spec.compares.len());
            if let MatchQueryStage::Present(qspec) = spec.match_query
                && let Err(err) = partitioner.route_match_arms(qspec, ordinal, cmp_len)
            {
                return Err(into_compile_error(rule.rule_name, err));
            }
            if let Err(err) = partitioner.route_extracts(&mut spec.extracts, ordinal) {
                return Err(into_compile_error(rule.rule_name, err));
            }
            if !spec.compares.is_empty() {
                compare_specs.push(MultiQuerySpec {
                    match_query: MatchQueryStage::Absent,
                    extracts: spec.extracts,
                    compares: spec.compares,
                });
                compare_ordinals.push(ordinal);
            }
            rule_names.push(rule.rule_name);
        }
        Ok(PartitionedPack {
            rule_names,
            settings: input.settings,
            partitions: partitioner.partitions,
            compare_specs,
            compare_ordinals,
        })
    }

    fn compile_one_language(
        &self,
        lang_idx: CompileLanguageIndex,
        part: LangPartition,
        rule_names: &[CompileRuleName],
        builtin_schema: &RelationSchema,
    ) -> Result<LoweredLangArtifacts, CompileError> {
        let lang = self
            .languages
            .get(lang_idx.0)
            .ok_or(CompileError::EmptyLanguages)?;
        let (grammar, caps) = (lang.vocab.grammar.as_slice(), lang.meta.capabilities);
        let match_plans = if part.match_specs.is_empty() {
            Vec::new()
        } else {
            self.query_builder
                .build_match_pack(&part.match_specs, &lang.vocab, lang.node_count, caps)
                .map_err(|e| {
                    map_pack_err(&part.match_ordinals, rule_names, e, PackPlanStage::Pattern)
                })?
                .0
        };
        let empty_program = self
            .compiler
            .compile_with_capabilities(grammar, caps, &[])?;
        let stage_one_match = if match_plans.is_empty() {
            CompiledStageOneMatch::Absent
        } else {
            CompiledStageOneMatch::Present(Box::new(self.compiler.compile_with_capabilities(
                grammar,
                caps,
                &match_plans,
            )?))
        };
        let extract_plan = if part.extracts.is_empty() {
            ExtractPlan::empty()
        } else {
            let reserved = self.builtin_files.relation_name.0.as_ref();
            if part
                .extracts
                .iter()
                .any(|e| e.relation.as_ref() == reserved)
            {
                return Err(CompileError::ReservedRelationName);
            }
            let specs: Vec<MultiQuerySpec> = part
                .extracts
                .into_iter()
                .map(|extract| MultiQuerySpec {
                    match_query: MatchQueryStage::Absent,
                    extracts: vec![extract],
                    compares: Vec::new(),
                })
                .collect();
            let qplans = self
                .query_builder
                .build_query_pack(
                    &specs,
                    &lang.vocab,
                    lang.node_count,
                    std::slice::from_ref(builtin_schema),
                    caps,
                )
                .map_err(|e| {
                    map_pack_err(
                        &part.extract_ordinals,
                        rule_names,
                        e,
                        PackPlanStage::Compare,
                    )
                })?
                .0;
            let (mut clauses, mut lang_schemas) = (Vec::new(), BTreeMap::new());
            for schema in qplans.into_iter().flat_map(|q| {
                clauses.extend(q.extract_plan.clauses);
                q.extract_plan.schemas
            }) {
                let key = OwnedRelationKey(Box::from(schema.name.as_ref()));
                match lang_schemas.get(&key) {
                    Some(existing) if existing != &schema => {
                        return Err(CompileError::ConflictingExtractSchema);
                    }
                    Some(_) => {}
                    None => drop(lang_schemas.insert(key, schema)),
                }
            }
            let mut merged = ExtractPlan::empty();
            merged.clauses = clauses;
            merged.schemas = lang_schemas.into_values().collect();
            merged
        };
        let extract =
            self.compare
                .compile_extract_with_capabilities(grammar, caps, &extract_plan)?;
        Ok(LoweredLangArtifacts {
            compiled: CompiledLanguageData {
                language_index: lang_idx,
                stage_one_match,
                match_rule_ordinals: part.match_ordinals.into_boxed_slice(),
                empty_program,
                has_extract: if extract_plan.clauses.is_empty() {
                    Flag::Lowered
                } else {
                    Flag::Raised
                },
                extract,
                kind_names: Box::<[CompiledKindName]>::from(lang),
            },
            match_plans,
            extract_plan,
        })
    }

    fn finish_unified_pack(
        &self,
        total_rules: CompiledRuleCount,
        partitioned: PartitionedPack,
        lang_artifacts: Vec<LoweredLangArtifacts>,
        builtin_schema: RelationSchema,
    ) -> Result<CompiledPackData, CompileError> {
        let total_extract_clauses: usize = lang_artifacts
            .iter()
            .map(|art| art.extract_plan.clauses.len())
            .sum();
        let compare_schemas = merge_compare_schemas(&lang_artifacts, builtin_schema)?;
        let mut compare_plans = Vec::with_capacity(partitioned.compare_specs.len());
        let mut compare_ordinals = Vec::with_capacity(partitioned.compare_specs.len());
        if !partitioned.compare_specs.is_empty() {
            let first = self.languages.first().ok_or(CompileError::EmptyLanguages)?;
            let qplans = self
                .query_builder
                .build_query_pack(
                    &partitioned.compare_specs,
                    &first.vocab,
                    first.node_count,
                    &compare_schemas,
                    first.meta.capabilities,
                )
                .map_err(|err| {
                    map_pack_err(
                        &partitioned.compare_ordinals,
                        &partitioned.rule_names,
                        err,
                        PackPlanStage::Compare,
                    )
                })?
                .0;
            for (ordinal, qplan) in partitioned.compare_ordinals.into_iter().zip(qplans) {
                if !qplan.compare_plan.clauses.is_empty() {
                    compare_plans.push(qplan.compare_plan);
                    compare_ordinals.push(ordinal);
                }
            }
        }
        let compare = self.compare.compile(compare_plans.as_slice())?;
        let compare_clause_count = CompiledClauseCount(self.compare.clause_count(&compare).0);
        let mut enc = CanonicalEncoder::start(DigestDomain(MULTI_FILE_DOMAIN));
        enc.write_count(CanonicalCount(self.languages.len()));
        self.languages
            .iter()
            .for_each(|l| enc.write_provider_meta(&l.meta, &l.vocab.grammar));
        enc.write_rules_and_settings(&partitioned.rule_names, &partitioned.settings);
        let compiled_langs: Box<[CompiledLanguageData]> = lang_artifacts
            .into_iter()
            .map(|art| {
                enc.write_count(CanonicalCount(art.match_plans.len()));
                enc.write_match_plans(&art.match_plans);
                enc.write_count(CanonicalCount(art.compiled.match_rule_ordinals.len()));
                art.compiled
                    .match_rule_ordinals
                    .iter()
                    .for_each(|o| enc.write_count(CanonicalCount(o.0)));
                enc.write_atoms(&ExtractPlanAtoms::from(&art.extract_plan).0);
                art.compiled
            })
            .collect();
        enc.write_count(CanonicalCount(compare_plans.len()));
        compare_plans
            .iter()
            .for_each(|p| enc.write_atoms(&ComparePlanAtoms::from(p).0));
        enc.write_count(CanonicalCount(compare_ordinals.len()));
        compare_ordinals
            .iter()
            .for_each(|o| enc.write_count(CanonicalCount(o.0)));
        let kind_count = match self.languages.as_ref() {
            [only] => CompiledKindCount(only.meta.vocab.kinds.0.len()),
            _ => CompiledKindCount(0_usize),
        };
        let seen: BTreeSet<CompileRuleOrdinal> = compiled_langs
            .iter()
            .flat_map(|a| a.match_rule_ordinals.iter().copied())
            .chain(compare_ordinals.iter().copied())
            .filter(|o| o.0 < total_rules.0)
            .collect();
        let compiled_rules = CompiledRuleCount(seen.len());
        Ok(CompiledPackData {
            execution: CompiledPackExecution::Unified {
                languages: compiled_langs,
                compare,
                compare_rule_ordinals: compare_ordinals.into_boxed_slice(),
            },
            fingerprint: enc.finish(),
            provider_contract: self.contract_digest,
            rule_count: compiled_rules,
            kind_count,
            extract_clause_count: CompiledClauseCount(total_extract_clauses),
            compare_clause_count,
        })
    }
}

impl<E: CompileEnv> CompileServicePort for CompileService<E> {
    fn provider_contract(&self) -> DigestBytes {
        self.contract_digest
    }

    fn compile_built(
        &self,
        input: CompileBuiltPackInput,
    ) -> Result<CompiledPackData, CompileError> {
        self.instruments
            .measure(PointName::from(CompilePoint::Compile), || {
                if input.rules.is_empty() {
                    return Err(CompileError::EmptyRulePack);
                }
                self.validate_languages()?;
                let total_rules = CompiledRuleCount(input.rules.len());
                let mut partitioned = self.partition_rules(input)?;
                if let ([lang], [part]) =
                    (self.languages.as_ref(), partitioned.partitions.as_slice())
                    && partitioned.compare_specs.is_empty()
                    && part.extracts.is_empty()
                    && part.match_specs.len() == total_rules.0
                {
                    let plans = self
                        .query_builder
                        .build_match_pack(
                            &part.match_specs,
                            &lang.vocab,
                            lang.node_count,
                            lang.meta.capabilities,
                        )
                        .map_err(|e| {
                            map_pack_err(
                                &part.match_ordinals,
                                &partitioned.rule_names,
                                e,
                                PackPlanStage::Pattern,
                            )
                        })?
                        .0;
                    return self.compile_single_file_plans(
                        &partitioned.rule_names,
                        &partitioned.settings,
                        &plans,
                    );
                }
                let builtin = RelationSchema::from(&self.builtin_files);
                let parts = std::mem::take(&mut partitioned.partitions);
                let names = &partitioned.rule_names;
                let lang_artifacts = parts
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| {
                        self.compile_one_language(CompileLanguageIndex(i), p, names, &builtin)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                self.finish_unified_pack(total_rules, partitioned, lang_artifacts, builtin)
            })
    }

    fn compile_plans(
        &self,
        input: CompilePlansPackInput,
    ) -> Result<CompiledPackData, CompileError> {
        self.instruments
            .measure(PointName::from(CompilePoint::Compile), || {
                self.compile_single_file_plans(&input.rule_names, &input.settings, &input.plans)
            })
    }
}
