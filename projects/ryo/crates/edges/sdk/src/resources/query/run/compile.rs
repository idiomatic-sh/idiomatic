//! SDK-owned sealed compilation and static validation binding queries directly to live language providers.

mod helpers;

use self::helpers::{
    BUILTIN_FILES_RELATION, HostedSchemaBuilder, build_param_bindings_slice, build_pattern_library,
    builtin_files_schema, lower_multi_file_pack, tagged_message,
};
use super::errors::RunError;
use super::multi_types::{MultiFilePackSpec, MultiFileQuerySpec, ValidatedQuerySummary};
use super::stream_types::QueryModule;
use super::types::{
    BoundProvider, ProgramFingerprintDigest, ProviderDescriptor, ProviderName, QueryPackSpec,
};
use instrumentation::{Instruments, Off};
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::direct_match::schema::ProgramProfile;
use ryo_plan::compare_plan::interface::ComparePlanServicePort as _;
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_plan::pattern_plan::types::PatternFault;
use ryo_query::inbound::use_cases::query::sealed::{
    MultiFilePackInputs, SealedMultiFileQuery, SealedQuery,
};
use ryo_query::inbound::use_cases::query::types::DescriptorSetting;
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName,
};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Convert a provider's live [`WalkVocabulary`] into `(KindVocabulary, node_count)`.
fn vocabulary_from_walk(
    provider_name: &ProviderName,
    walk: WalkVocabulary,
) -> Result<(KindVocabulary, Count), RunError> {
    if walk.node_kinds.0 > walk.kinds.0.len() {
        return Err(RunError::InvalidSpec(String::from(
            "provider vocabulary node_kinds exceeds kinds length",
        )));
    }
    let built = KindVocabulary {
        grammar: walk.grammar,
        roots: walk
            .roots
            .into_iter()
            .map(|word| KindWord::from(String::from(word.0)))
            .collect(),
        language: LanguageName::from(provider_name.0.clone()),
        kinds: walk
            .kinds
            .0
            .into_iter()
            .map(|word| KindWord::from(String::from(word.0)))
            .collect(),
        fields: walk
            .fields
            .0
            .into_iter()
            .map(|word| FieldWord::from(String::from(word.0)))
            .collect(),
        fixed: walk
            .fixed
            .0
            .into_iter()
            .map(|word| FixedName::from(String::from(word.0)))
            .collect(),
    };
    Ok((built, walk.node_kinds))
}

/// Format a [`PatternFault`] into a [`RunError::Compile`] outside the rule loop.
#[cold]
fn format_pattern_fault(err: &PatternFault) -> RunError {
    let msg = match err {
        PatternFault::Syntax(_) => String::from("malformed query pattern syntax"),
        PatternFault::Suppression(name) => tagged_message("unknown suppression ", name.as_ref()),
        PatternFault::Kind(name) => tagged_message("unknown syntax kind ", name.as_ref()),
        PatternFault::Field(name) => tagged_message("unknown syntax field ", name.as_ref()),
        PatternFault::Definition(name) => {
            tagged_message("unknown or recursive definition ", name.as_ref())
        }
        PatternFault::Duplicate(name) => tagged_message("duplicate declaration ", name.as_ref()),
        PatternFault::Binding(name) => {
            tagged_message("unbound or non-projectable binding ", name.as_ref())
        }
        PatternFault::Element => String::from("incompatible pattern element property or child"),
        PatternFault::Range => String::from("pattern number exceeds operand range"),
    };
    RunError::Compile(msg)
}

/// Deferred rule-lowering failure materialized after exiting the rule loop.
enum RuleLowerFault {
    /// Every rule lowered cleanly.
    Clean,
    /// A rule declared a blank name or source.
    Blank,
    /// Rule pattern lowering failed with a [`PatternFault`].
    Pattern(PatternFault),
}

/// Opaque SDK-owned sealed Stage-1 query executable bound directly to its compiled language provider.
#[derive(Clone, Debug)]
pub struct CompiledQuery<P> {
    /// Sealed executable owning `DirectProgram`, `provider: P`, derived fingerprint, and identity domain.
    sealed: SealedQuery<P>,
    /// Canonical provider identity bound at compile time.
    provider_name: ProviderName,
}

impl<P> CompiledQuery<P>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
{
    /// Lower, capability-check, and physically compile `spec` against `provider` with `instrumentation::Off`.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] or [`RunError::Compile`] if any rule fails syntax,
    /// vocabulary, provider-capability, or physical compilation checks.
    pub fn compile(provider: BoundProvider<P>, spec: &QueryPackSpec) -> Result<Self, RunError> {
        Self::compile_with_instruments(provider, spec, Off)
    }

    /// Lower, capability-check, and physically compile `spec` against `provider` using caller-selected `instruments`.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] or [`RunError::Compile`] if any rule fails syntax,
    /// vocabulary, provider-capability, or physical compilation checks.
    pub fn compile_with_instruments<I>(
        provider: BoundProvider<P>,
        spec: &QueryPackSpec,
        instruments: I,
    ) -> Result<Self, RunError>
    where
        I: Instruments,
    {
        Self::compile_with_modules(provider, spec, &[], instruments)
    }

    /// Lower, capability-check, and physically compile `spec` with shared RyoQL fragment `modules`
    /// against `provider` using caller-selected `instruments`.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`] or [`RunError::Compile`] if any module or rule fails
    /// syntax, vocabulary, provider-capability, or physical compilation checks.
    pub fn compile_with_modules<I>(
        provider: BoundProvider<P>,
        spec: &QueryPackSpec,
        modules: &[QueryModule],
        instruments: I,
    ) -> Result<Self, RunError>
    where
        I: Instruments,
    {
        if spec.rules.is_empty() {
            return Err(RunError::InvalidSpec(String::from(
                "query pack must contain at least one rule",
            )));
        }
        let library = build_pattern_library(modules)?;
        let walk_vocab = provider.grammar();
        let capabilities = provider.capabilities();
        let (provider_name, raw_provider) = provider.into_parts();
        let (vocab, node_count) = vocabulary_from_walk(&provider_name, walk_vocab)?;

        let tokens = ryo_ryoql::query_tokens::factory::new(instruments.clone());
        let parser = ryo_ryoql::factory::new(tokens, library, instruments.clone());
        let planner = ryo_plan::factory::new(parser, instruments.clone());

        let mut plans = Vec::with_capacity(spec.rules.len());
        let mut rule_names = Vec::with_capacity(spec.rules.len());
        let mut fault = RuleLowerFault::Clean;
        for rule in &spec.rules {
            if rule.name.trim().is_empty() || rule.source.trim().is_empty() {
                fault = RuleLowerFault::Blank;
                break;
            }
            match planner.lower_with_capabilities(
                rule.source.as_str().into(),
                &vocab,
                node_count,
                capabilities,
            ) {
                Ok(plan) => {
                    plans.push(plan);
                    rule_names.push(Box::from(rule.name.as_str()));
                }
                Err(err) => {
                    fault = RuleLowerFault::Pattern(err);
                    break;
                }
            }
        }
        match fault {
            RuleLowerFault::Clean => {}
            RuleLowerFault::Blank => {
                return Err(RunError::InvalidSpec(String::from(
                    "rule name and source must not be blank",
                )));
            }
            RuleLowerFault::Pattern(err) => return Err(format_pattern_fault(&err)),
        }
        let mut settings: Vec<DescriptorSetting> = spec
            .settings
            .iter()
            .map(|setting| DescriptorSetting {
                key: Box::from(setting.key.as_str()),
                value: Box::from(setting.value.as_str()),
            })
            .collect();
        let mut sorted_modules: Vec<&QueryModule> = modules.iter().collect();
        sorted_modules.sort_unstable_by(|lhs, rhs| lhs.name.cmp(&rhs.name));
        let mut key_buf = String::with_capacity(64_usize);
        for module in sorted_modules {
            key_buf.clear();
            key_buf.push_str("module:");
            key_buf.push_str(module.name.as_str());
            settings.push(DescriptorSetting {
                key: Box::from(key_buf.as_str()),
                value: Box::from(module.source.as_str()),
            });
        }

        let sealed = SealedQuery::compile(
            raw_provider,
            provider_name.0.as_str(),
            &rule_names,
            &settings,
            &plans,
            instruments,
        )
        .map_err(|err| RunError::Compile(err.to_string()))?;

        Ok(Self {
            sealed,
            provider_name,
        })
    }

    /// Return the internally derived content-addressed fingerprint of this sealed executable.
    #[must_use]
    pub const fn fingerprint(&self) -> ProgramFingerprintDigest {
        ProgramFingerprintDigest(*self.sealed.fingerprint().as_bytes())
    }

    /// Return the number of compiled rules in this sealed executable.
    #[must_use]
    pub const fn rule_count(&self) -> usize {
        self.sealed.domain().rule_count
    }

    /// Borrow the static compile-time [`ProgramProfile`] for explain/hygiene inspection.
    #[must_use]
    pub const fn program_profile(&self) -> &ProgramProfile {
        self.sealed.program_profile()
    }

    /// Borrow the ordered vocabulary syntax kind names indexed by `KindBits`.
    #[must_use]
    pub fn kind_names(&self) -> &[Box<str>] {
        self.sealed.kind_names()
    }

    /// Build the [`ProviderDescriptor`] corresponding to this sealed executable's bound provider.
    #[must_use]
    pub fn provider_descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: self.provider_name.clone(),
        }
    }

    /// Extract the inner [`SealedQuery`] for internal SDK composition.
    pub(crate) fn into_sealed(self) -> SealedQuery<P> {
        self.sealed
    }
}

/// Opaque SDK-owned sealed 2-stage multi-file query retaining the compiled Stage-1 ordinary
/// `DirectProgram`, `ExtractProgram`, `CompareProgram`, expected hosted schemas, and provider `P`.
#[derive(Clone, Debug)]
pub struct CompiledMultiFileQuery<P> {
    /// Sealed 2-stage executable bound directly to `provider: P`.
    sealed: SealedMultiFileQuery<P>,
    /// Canonical provider identity bound at compile time.
    provider_name: ProviderName,
    /// Summary of validated clause counts and extracted relation names.
    summary: ValidatedQuerySummary,
}

impl<P> CompiledMultiFileQuery<P>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Send + Sync,
{
    /// Parse, validate, capability-check, and physically compile all stages of `spec` against `provider`.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`], [`RunError::ReservedRelationName`],
    /// [`RunError::DuplicateRelationName`], [`RunError::InvalidHostedRelation`], or
    /// [`RunError::Compile`] if any validation or compilation check fails.
    pub fn compile(
        provider: BoundProvider<P>,
        spec: &MultiFileQuerySpec,
    ) -> Result<Self, RunError> {
        Self::compile_with_instruments(provider, spec, Off)
    }

    /// Parse, validate, capability-check, and physically compile all stages of `spec` against
    /// `provider` using caller-selected `instruments`.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`], [`RunError::ReservedRelationName`],
    /// [`RunError::DuplicateRelationName`], [`RunError::InvalidHostedRelation`], or
    /// [`RunError::Compile`] if any validation or compilation check fails.
    pub fn compile_with_instruments<I>(
        provider: BoundProvider<P>,
        spec: &MultiFileQuerySpec,
        instruments: I,
    ) -> Result<Self, RunError>
    where
        I: Instruments,
    {
        if spec.source.trim().is_empty() {
            return Err(RunError::InvalidSpec(String::from(
                "query source must not be blank",
            )));
        }
        let walk_vocab = provider.grammar();
        let capabilities = provider.capabilities();
        let (provider_name, raw_provider) = provider.into_parts();
        let (vocab, node_count) = vocabulary_from_walk(&provider_name, walk_vocab)?;
        let (mut planner_schemas, expected_hosted_schemas) =
            HostedSchemaBuilder::new().build_all(&spec.hosted_schemas)?;
        planner_schemas.push(builtin_files_schema());
        let bindings = build_param_bindings_slice(&spec.params)?;

        let tokens = ryo_ryoql::query_tokens::factory::new(instruments.clone());
        let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), instruments.clone());
        let planner = ryo_plan::compare_plan::factory::new(parser, instruments.clone());
        let query_plan = planner
            .plan_query_with_capabilities(
                spec.source.as_str().into(),
                &vocab,
                node_count,
                &planner_schemas,
                &bindings,
                capabilities,
            )
            .map_err(|err| RunError::Compile(err.to_string()))?;

        let mut names: BTreeSet<&str> = planner_schemas
            .iter()
            .filter(|schema| schema.name.as_ref() != BUILTIN_FILES_RELATION)
            .map(|schema| schema.name.as_ref())
            .collect();
        for schema in &query_plan.extract_plan.schemas {
            let rel_name = schema.name.as_ref();
            if rel_name == BUILTIN_FILES_RELATION {
                return Err(RunError::ReservedRelationName);
            }
            if !names.insert(rel_name) {
                return Err(RunError::DuplicateRelationName);
            }
        }

        let sealed = SealedMultiFileQuery::compile(
            raw_provider,
            provider_name.0.as_str(),
            &query_plan,
            expected_hosted_schemas,
            instruments,
        )
        .map_err(|err| RunError::Compile(err.to_string()))?;

        let extracted_relations = sealed
            .extract()
            .relations()
            .iter()
            .map(|header| String::from(header.name.as_ref()))
            .collect();
        let summary = ValidatedQuerySummary {
            match_clauses: sealed.match_clause_count(),
            extract_clauses: query_plan.extract_plan.clauses.len(),
            compare_clauses: sealed.compare().clause_count().0,
            extracted_relations,
        };
        Ok(Self {
            sealed,
            provider_name,
            summary,
        })
    }

    /// Compile a fused multi-rule 2-stage pack with per-rule parameter bindings and shared modules
    /// against `provider`, preserving every rule's positional ordinal `0..spec.rules.len()`.
    ///
    /// # Errors
    /// Returns [`RunError::InvalidSpec`], [`RunError::ReservedRelationName`],
    /// [`RunError::DuplicateRelationName`], [`RunError::InvalidHostedRelation`], or
    /// [`RunError::Compile`] if any rule, module, schema, capability, or compilation check fails.
    pub fn compile_pack_with_instruments<I>(
        provider: BoundProvider<P>,
        spec: &MultiFilePackSpec,
        instruments: I,
    ) -> Result<Self, RunError>
    where
        I: Instruments,
    {
        if spec.rules.is_empty() {
            return Err(RunError::InvalidSpec(String::from(
                "multi-file query pack must contain at least one rule",
            )));
        }
        let library = build_pattern_library(&spec.modules)?;
        let walk_vocab = provider.grammar();
        let capabilities = provider.capabilities();
        let (provider_name, raw_provider) = provider.into_parts();
        let (vocab, node_count) = vocabulary_from_walk(&provider_name, walk_vocab)?;
        let (mut planner_schemas, expected_hosted_schemas) =
            HostedSchemaBuilder::new().build_all(&spec.hosted_schemas)?;
        planner_schemas.push(builtin_files_schema());

        let lowered = lower_multi_file_pack(
            spec,
            library,
            &vocab,
            node_count,
            &planner_schemas,
            capabilities,
            instruments.clone(),
        )?;
        let extract_clauses = lowered.extract_plan.clauses.len();
        let sealed = SealedMultiFileQuery::compile_pack(
            raw_provider,
            MultiFilePackInputs {
                adapter_id: provider_name.0.as_str(),
                match_plans: &lowered.match_plans,
                match_rule_ordinals: lowered.match_rule_ordinals,
                extract_plan: &lowered.extract_plan,
                compare_plans: &lowered.compare_plans,
                compare_rule_ordinals: lowered.compare_rule_ordinals,
                expected_hosted_schemas,
            },
            instruments,
        )
        .map_err(|err| RunError::Compile(err.to_string()))?;

        let extracted_relations = sealed
            .extract()
            .relations()
            .iter()
            .map(|header| String::from(header.name.as_ref()))
            .collect();
        let summary = ValidatedQuerySummary {
            match_clauses: sealed.match_clause_count(),
            extract_clauses,
            compare_clauses: sealed.compare().clause_count().0,
            extracted_relations,
        };
        Ok(Self {
            sealed,
            provider_name,
            summary,
        })
    }

    /// Inspect the validated summary of clauses and extracted relations in this compiled query.
    #[must_use]
    pub const fn summary(&self) -> &ValidatedQuerySummary {
        &self.summary
    }

    /// Return the internally derived content-addressed fingerprint of this sealed multi-file query.
    #[must_use]
    pub const fn fingerprint(&self) -> ProgramFingerprintDigest {
        ProgramFingerprintDigest(*self.sealed.fingerprint().as_bytes())
    }

    /// Build the [`ProviderDescriptor`] corresponding to this sealed executable's bound provider.
    #[must_use]
    pub fn provider_descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            name: self.provider_name.clone(),
        }
    }

    /// Extract the inner [`SealedMultiFileQuery`] for internal SDK composition.
    pub(crate) fn into_sealed(self) -> SealedMultiFileQuery<P> {
        self.sealed
    }
}

/// Validate and physically compile `spec` against `provider`'s live grammar and capabilities
/// without opening any source files.
///
/// # Errors
/// Propagates any syntax, parameter, schema, capability, relation-naming, or physical compilation failure.
pub fn validate_multi_file_query<P, I>(
    provider: &BoundProvider<P>,
    spec: &MultiFileQuerySpec,
    instruments: I,
) -> Result<ValidatedQuerySummary, RunError>
where
    P: SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync,
    I: Instruments,
{
    let compiled =
        CompiledMultiFileQuery::compile_with_instruments(provider.clone(), spec, instruments)?;
    Ok(compiled.summary)
}
