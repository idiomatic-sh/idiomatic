//! SDK-owned sealed compilation and static validation binding queries directly to live language providers.

use super::errors::RunError;
use super::multi_types::{
    HostedCellType, HostedColumnNullability, HostedColumnSchema, HostedRelationSchema,
    MultiFileQuerySpec, QueryParamValue, ValidatedQuerySummary,
};
use super::types::{
    BoundProvider, ProgramFingerprintDigest, ProviderDescriptor, ProviderName, QueryPackSpec,
};
use instrumentation::{Instruments, Off};
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_plan::compare_plan::interface::ComparePlanServicePort as _;
use ryo_plan::compare_plan::types::{
    CompareCellType, ParamValue, ParameterBindings, RelationColumnSchema, RelationSchema,
};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_plan::pattern_plan::types::PatternFault;
use ryo_query::inbound::use_cases::query::sealed::{
    ColumnNullability, ExpectedHostedColumn, ExpectedHostedSchema, SealedMultiFileQuery,
    SealedQuery,
};
use ryo_query::inbound::use_cases::query::types::DescriptorSetting;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName,
};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Reserved built-in relation name populated from the accepted input file list.
const BUILTIN_FILES_RELATION: &str = "files";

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

/// Convert SDK [`HostedCellType`] to core [`CompareCellType`].
const fn to_core_cell_type(cell_type: HostedCellType) -> CompareCellType {
    match cell_type {
        HostedCellType::Text => CompareCellType::Text,
        HostedCellType::Number => CompareCellType::Number,
        HostedCellType::File => CompareCellType::File,
        HostedCellType::Span => CompareCellType::Span,
    }
}

/// Convert SDK [`HostedColumnNullability`] to core [`ColumnNullability`].
const fn to_core_nullability(nullability: HostedColumnNullability) -> ColumnNullability {
    match nullability {
        HostedColumnNullability::NonNull => ColumnNullability::NonNull,
        HostedColumnNullability::Nullable => ColumnNullability::Nullable,
    }
}

/// Stateful validator and builder lowering SDK hosted schemas into planner and runtime contracts.
struct HostedSchemaBuilder<'a> {
    /// Relation names already claimed in this query spec.
    seen_relations: BTreeSet<&'a str>,
    /// Column names seen within the current relation schema.
    col_names: BTreeSet<&'a str>,
}

impl<'a> HostedSchemaBuilder<'a> {
    /// Construct an empty hosted schema builder.
    const fn new() -> Self {
        Self {
            seen_relations: BTreeSet::new(),
            col_names: BTreeSet::new(),
        }
    }

    /// Validate that every column name in one relation is non-blank and unique.
    fn validate_columns(&mut self, columns: &'a [HostedColumnSchema]) -> Result<(), RunError> {
        self.col_names = BTreeSet::new();
        for col in columns {
            if col.name.trim().is_empty() || !self.col_names.insert(col.name.as_str()) {
                return Err(RunError::InvalidHostedRelation);
            }
        }
        Ok(())
    }

    /// Convert and validate SDK [`HostedRelationSchema`] definitions into planner and runtime contracts.
    fn build_all(
        &mut self,
        schemas: &'a [HostedRelationSchema],
    ) -> Result<(Vec<RelationSchema>, Vec<ExpectedHostedSchema>), RunError> {
        let mut planner_out = Vec::with_capacity(schemas.len());
        let mut expected_out = Vec::with_capacity(schemas.len());
        for schema in schemas {
            let name = schema.name.as_str();
            if name.trim().is_empty() {
                return Err(RunError::InvalidHostedRelation);
            }
            if name == BUILTIN_FILES_RELATION {
                return Err(RunError::ReservedRelationName);
            }
            if !self.seen_relations.insert(name) {
                return Err(RunError::DuplicateRelationName);
            }
            self.validate_columns(&schema.columns)?;
            let planner_cols: Vec<RelationColumnSchema> = schema
                .columns
                .iter()
                .map(|col| RelationColumnSchema {
                    name: WordText::from(col.name.as_str()),
                    cell_type: to_core_cell_type(col.cell_type),
                })
                .collect();
            let expected_cols: Box<[ExpectedHostedColumn]> = schema
                .columns
                .iter()
                .map(|col| ExpectedHostedColumn {
                    name: Box::from(col.name.as_str()),
                    cell_type: to_core_cell_type(col.cell_type),
                    nullability: to_core_nullability(col.nullability),
                })
                .collect();
            planner_out.push(RelationSchema {
                name: WordText::from(name),
                columns: planner_cols,
            });
            expected_out.push(ExpectedHostedSchema {
                name: Box::from(name),
                columns: expected_cols,
            });
        }
        Ok((planner_out, expected_out))
    }
}

/// Build a diagnostic error message concatenating `prefix` and a backtick-quoted `name`.
#[cold]
fn tagged_message(prefix: &str, name: &str) -> String {
    let mut msg = String::with_capacity(prefix.len() + name.len() + 2);
    msg.push_str(prefix);
    msg.push('`');
    msg.push_str(name);
    msg.push('`');
    msg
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

/// Deferred parameter validation failure materialized after exiting the binding loop.
enum ParamBindFault<'a> {
    /// Every parameter binding validated cleanly.
    Clean,
    /// A parameter binding declared a blank name.
    Blank,
    /// A parameter name was bound more than once.
    Duplicate(&'a str),
}

/// Convert SDK parameter bindings into internal `ParameterBindings`.
fn build_param_bindings(spec: &MultiFileQuerySpec) -> Result<ParameterBindings, RunError> {
    let mut bindings = ParameterBindings::empty();
    let mut fault = ParamBindFault::Clean;
    for binding in &spec.params {
        if binding.name.trim().is_empty() {
            fault = ParamBindFault::Blank;
            break;
        }
        let val = match &binding.value {
            QueryParamValue::Text(text) => ParamValue::Text(WordText::from(text.as_str())),
            QueryParamValue::Number(num) => ParamValue::Number(Integer::from(*num)),
            QueryParamValue::TextList(items) => ParamValue::TextList(
                items
                    .iter()
                    .map(|item| WordText::from(item.as_str()))
                    .collect(),
            ),
            QueryParamValue::NumberList(items) => {
                ParamValue::NumberList(items.iter().copied().map(Integer::from).collect())
            }
        };
        if bindings
            .0
            .insert(WordText::from(binding.name.as_str()), val)
            .is_some()
        {
            fault = ParamBindFault::Duplicate(binding.name.as_str());
            break;
        }
    }
    match fault {
        ParamBindFault::Clean => Ok(bindings),
        ParamBindFault::Blank => Err(RunError::InvalidSpec(String::from(
            "query parameter name must not be blank",
        ))),
        ParamBindFault::Duplicate(name) => Err(RunError::InvalidSpec(tagged_message(
            "duplicate query parameter binding ",
            name,
        ))),
    }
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

/// Build the built-in `files` relation schema (`path: File, lines: Number, bytes: Number`).
fn builtin_files_schema() -> RelationSchema {
    RelationSchema {
        name: WordText::from(BUILTIN_FILES_RELATION),
        columns: vec![
            RelationColumnSchema {
                name: WordText::from("path"),
                cell_type: CompareCellType::File,
            },
            RelationColumnSchema {
                name: WordText::from("lines"),
                cell_type: CompareCellType::Number,
            },
            RelationColumnSchema {
                name: WordText::from("bytes"),
                cell_type: CompareCellType::Number,
            },
        ],
    }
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
        if spec.rules.is_empty() {
            return Err(RunError::InvalidSpec(String::from(
                "query pack must contain at least one rule",
            )));
        }
        let walk_vocab = provider.grammar();
        let capabilities = provider.capabilities();
        let (provider_name, raw_provider) = provider.into_parts();
        let (vocab, node_count) = vocabulary_from_walk(&provider_name, walk_vocab)?;

        let tokens = ryo_ryoql::query_tokens::factory::new(instruments.clone());
        let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), instruments.clone());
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
        let settings: Vec<DescriptorSetting> = spec
            .settings
            .iter()
            .map(|setting| DescriptorSetting {
                key: Box::from(setting.key.as_str()),
                value: Box::from(setting.value.as_str()),
            })
            .collect();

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
        let bindings = build_param_bindings(spec)?;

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
