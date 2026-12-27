//! Compilation helpers for hosted schema lowering, parameter bindings, pattern libraries, and multi-file packs.

use super::super::errors::RunError;
use super::super::multi_types::{
    HostedCellType, HostedColumnNullability, HostedColumnSchema, HostedRelationSchema,
    MultiFilePackSpec, QueryParamBinding, QueryParamValue,
};
use super::super::stream_types::QueryModule;
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_plan::compare_plan::interface::ComparePlanServicePort as _;
use ryo_plan::compare_plan::types::{
    CompareCellType, ComparePlan, ExtractPlan, ParamValue, ParameterBindings, RelationColumnSchema,
    RelationSchema, StageOneMatch,
};
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_query::inbound::use_cases::query::sealed::{
    ColumnNullability, ExpectedHostedColumn, ExpectedHostedSchema,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

/// Reserved built-in relation name populated from the accepted input file list.
pub(super) const BUILTIN_FILES_RELATION: &str = "files";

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
pub(super) struct HostedSchemaBuilder<'a> {
    /// Relation names already claimed in this query spec.
    seen_relations: BTreeSet<&'a str>,
    /// Column names seen within the current relation schema.
    col_names: BTreeSet<&'a str>,
}

impl<'a> HostedSchemaBuilder<'a> {
    /// Construct an empty hosted schema builder.
    pub(super) const fn new() -> Self {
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
    pub(super) fn build_all(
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
pub(super) fn tagged_message(prefix: &str, name: &str) -> String {
    let mut msg = String::with_capacity(prefix.len() + name.len() + 2);
    msg.push_str(prefix);
    msg.push('`');
    msg.push_str(name);
    msg.push('`');
    msg
}

/// Deferred module validation failure materialized after exiting the module loop.
enum ModuleFault {
    /// Every query module validated cleanly.
    Clean,
    /// A query module declared a blank name.
    Blank,
}

/// Build a `PatternLibrary` from caller-supplied [`QueryModule`] definitions, rejecting blank names.
pub(super) fn build_pattern_library(modules: &[QueryModule]) -> Result<PatternLibrary, RunError> {
    let mut library = PatternLibrary::empty();
    let mut fault = ModuleFault::Clean;
    for module in modules {
        if module.name.trim().is_empty() {
            fault = ModuleFault::Blank;
            break;
        }
        drop(
            library
                .0
                .insert(module.name.as_str().into(), module.source.as_str().into()),
        );
    }
    match fault {
        ModuleFault::Clean => Ok(library),
        ModuleFault::Blank => Err(RunError::InvalidSpec(String::from(
            "query module name must not be blank",
        ))),
    }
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
pub(super) fn build_param_bindings_slice(
    params: &[QueryParamBinding],
) -> Result<ParameterBindings, RunError> {
    let mut bindings = ParameterBindings::empty();
    let mut fault = ParamBindFault::Clean;
    for binding in params {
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

/// Build the built-in `files` relation schema (`path: File, lines: Number, bytes: Number`).
pub(super) fn builtin_files_schema() -> RelationSchema {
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

/// Aggregated lowered plans produced for a fused multi-rule 2-stage pack.
pub(super) struct LoweredMultiFilePack {
    /// Stage-1 ordinary match plans.
    pub(super) match_plans: Vec<MatchPlan>,
    /// Original pack rule ordinals for `match_plans`.
    pub(super) match_rule_ordinals: Vec<usize>,
    /// Merged Stage-1 extraction plan across all rules.
    pub(super) extract_plan: ExtractPlan,
    /// Stage-2 comparison plans.
    pub(super) compare_plans: Vec<ComparePlan>,
    /// Original pack rule ordinals for `compare_plans`.
    pub(super) compare_rule_ordinals: Vec<usize>,
}

/// Deferred multi-file pack lowering failure materialized after exiting the rule loop.
enum PackLowerFault<'a> {
    /// Every rule in the pack lowered cleanly.
    Clean,
    /// A rule declared a blank name or source.
    Blank,
    /// Query planning failed for rule `name` with planner fault `error`.
    Plan {
        /// Rule name that failed planning.
        name: &'a str,
        /// Underlying planner error formatted outside the loop.
        error: ryo_plan::compare_plan::errors::ComparePlanError,
    },
    /// Extracted relation collided with built-in `files`.
    ReservedRelation,
    /// Extracted relation collided with a hosted relation.
    DuplicateRelation,
    /// Two rules declared incompatible schemas for the same extracted relation.
    ConflictingSchema(WordText),
}

/// Stateful accumulator merging Stage-1 and Stage-2 plans across a multi-rule pack.
struct MultiFilePackAccumulator {
    /// Stage-1 ordinary match plans.
    match_plans: Vec<MatchPlan>,
    /// Original pack rule ordinals for `match_plans`.
    match_rule_ordinals: Vec<usize>,
    /// Merged Stage-1 extraction clauses.
    extract_clauses: Vec<ryo_plan::compare_plan::types::ExtractClause>,
    /// Merged Stage-1 extraction schemas keyed by relation name.
    extract_schema_by_name: BTreeMap<Box<str>, RelationSchema>,
    /// Stage-2 comparison plans.
    compare_plans: Vec<ComparePlan>,
    /// Original pack rule ordinals for `compare_plans`.
    compare_rule_ordinals: Vec<usize>,
}

impl MultiFilePackAccumulator {
    /// Construct an accumulator pre-sized for `rule_count` rules.
    fn with_capacity(rule_count: usize) -> Self {
        Self {
            match_plans: Vec::with_capacity(rule_count),
            match_rule_ordinals: Vec::with_capacity(rule_count),
            extract_clauses: Vec::new(),
            extract_schema_by_name: BTreeMap::new(),
            compare_plans: Vec::with_capacity(rule_count),
            compare_rule_ordinals: Vec::with_capacity(rule_count),
        }
    }

    /// Merge one rule's extracted relation schemas while enforcing uniqueness and compatibility.
    fn merge_extract_schemas(
        &mut self,
        schemas: Vec<RelationSchema>,
        hosted_names: &BTreeSet<&str>,
    ) -> PackLowerFault<'static> {
        for schema in schemas {
            let rel_name = schema.name.as_ref();
            if rel_name == BUILTIN_FILES_RELATION {
                return PackLowerFault::ReservedRelation;
            }
            if hosted_names.contains(rel_name) {
                return PackLowerFault::DuplicateRelation;
            }
            if let Some(existing) = self.extract_schema_by_name.get(rel_name) {
                if existing != &schema {
                    return PackLowerFault::ConflictingSchema(schema.name);
                }
            } else {
                drop(
                    self.extract_schema_by_name
                        .insert(Box::from(rel_name), schema),
                );
            }
        }
        PackLowerFault::Clean
    }

    /// Record one lowered rule plan into this pack accumulator.
    fn absorb_rule(
        &mut self,
        rule_idx: usize,
        qplan: ryo_plan::compare_plan::types::QueryPlan,
        hosted_names: &BTreeSet<&str>,
    ) -> PackLowerFault<'static> {
        if let StageOneMatch::Present(plan) = qplan.match_plan {
            self.match_plans.push(*plan);
            self.match_rule_ordinals.push(rule_idx);
        }
        if !qplan.extract_plan.clauses.is_empty() {
            self.extract_clauses.extend(qplan.extract_plan.clauses);
            let fault = self.merge_extract_schemas(qplan.extract_plan.schemas, hosted_names);
            if !matches!(fault, PackLowerFault::Clean) {
                return fault;
            }
        }
        if !qplan.compare_plan.clauses.is_empty() {
            self.compare_plans.push(qplan.compare_plan);
            self.compare_rule_ordinals.push(rule_idx);
        }
        PackLowerFault::Clean
    }

    /// Finalize accumulated plans into [`LoweredMultiFilePack`].
    fn finish(self) -> LoweredMultiFilePack {
        let mut extract_plan = ExtractPlan::empty();
        extract_plan.clauses = self.extract_clauses;
        extract_plan.schemas = self.extract_schema_by_name.into_values().collect();
        LoweredMultiFilePack {
            match_plans: self.match_plans,
            match_rule_ordinals: self.match_rule_ordinals,
            extract_plan,
            compare_plans: self.compare_plans,
            compare_rule_ordinals: self.compare_rule_ordinals,
        }
    }
}

/// Convert a [`PackLowerFault`] into its SDK [`RunError`] outside the rule loop.
#[cold]
fn finish_pack_lower_fault(fault: PackLowerFault<'_>) -> RunError {
    match fault {
        PackLowerFault::Clean => RunError::Compile(String::from("unexpected clean fault")),
        PackLowerFault::Blank => {
            RunError::InvalidSpec(String::from("rule name and source must not be blank"))
        }
        PackLowerFault::Plan { name, error } => {
            let detail = error.to_string();
            let mut msg = String::with_capacity(name.len() + detail.len() + 2);
            msg.push_str(name);
            msg.push_str(": ");
            msg.push_str(detail.as_str());
            RunError::Compile(msg)
        }
        PackLowerFault::ReservedRelation => RunError::ReservedRelationName,
        PackLowerFault::DuplicateRelation => RunError::DuplicateRelationName,
        PackLowerFault::ConflictingSchema(name) => RunError::Compile(tagged_message(
            "conflicting extracted relation schema ",
            name.as_ref(),
        )),
    }
}

/// Lower all rules in `spec` into merged Stage-1 match, extract, and Stage-2 compare plans.
pub(super) fn lower_multi_file_pack<I>(
    spec: &MultiFilePackSpec,
    library: PatternLibrary,
    vocab: &KindVocabulary,
    node_count: Count,
    planner_schemas: &[RelationSchema],
    capabilities: ProviderCapabilities,
    instruments: I,
) -> Result<LoweredMultiFilePack, RunError>
where
    I: Instruments,
{
    let tokens = ryo_ryoql::query_tokens::factory::new(instruments.clone());
    let parser = ryo_ryoql::factory::new(tokens, library, instruments.clone());
    let planner = ryo_plan::compare_plan::factory::new(parser, instruments);

    let rule_bindings: Vec<ParameterBindings> = spec
        .rules
        .iter()
        .map(|rule| build_param_bindings_slice(&rule.params))
        .collect::<Result<Vec<_>, _>>()?;
    let hosted_names: BTreeSet<&str> = planner_schemas
        .iter()
        .filter(|schema| schema.name.as_ref() != BUILTIN_FILES_RELATION)
        .map(|schema| schema.name.as_ref())
        .collect();
    let mut accum = MultiFilePackAccumulator::with_capacity(spec.rules.len());
    let mut fault = PackLowerFault::Clean;

    for (rule_idx, (rule, bindings)) in spec.rules.iter().zip(rule_bindings.iter()).enumerate() {
        if rule.name.trim().is_empty() || rule.source.trim().is_empty() {
            fault = PackLowerFault::Blank;
            break;
        }
        match planner.plan_query_with_capabilities(
            rule.source.as_str().into(),
            vocab,
            node_count,
            planner_schemas,
            bindings,
            capabilities,
        ) {
            Ok(qplan) => {
                fault = accum.absorb_rule(rule_idx, qplan, &hosted_names);
                if !matches!(fault, PackLowerFault::Clean) {
                    break;
                }
            }
            Err(error) => {
                fault = PackLowerFault::Plan {
                    name: rule.name.as_str(),
                    error,
                };
                break;
            }
        }
    }
    if !matches!(fault, PackLowerFault::Clean) {
        return Err(finish_pack_lower_fault(fault));
    }
    Ok(accum.finish())
}
