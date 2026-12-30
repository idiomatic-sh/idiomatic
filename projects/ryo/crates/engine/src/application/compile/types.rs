//! Plain data types exchanged across `CompileServicePort`.

use super::constants::COMPILE_POINT;
use instrumentation::PointName;
use ryo_language::ProviderCapabilities;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_operators::compare::schema::{CompareProgram, ExtractProgram};
use ryo_operators::direct_match::schema::DirectProgram;
use ryo_plan::compare_plan::types::{
    CompareCellType, ComparePlan, ExtractPlan, ParameterBindings, QueryPlan,
};
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_plan::query_builder::types::{MultiQuerySpec, QuerySpec};

/// Raw 32-byte SHA-256 content digest derived internally for a compiled pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DigestBytes(pub(crate) [u8; 32]);

/// Logical adapter identifier baked into derived pack fingerprints.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileAdapterId(pub(crate) Box<str>);

/// Authoritative provider behavioral identity baked into derived pack fingerprints.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileProviderId(pub(crate) Box<str>);

/// Canonical rule identifier submitted for compilation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileRuleName(pub(crate) Box<str>);

/// RyoQL rule source text submitted for compilation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompileRuleSource(pub(crate) Box<str>);

/// Execution setting key baked into derived pack fingerprints.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileSettingKey(pub(crate) Box<str>);

/// Execution setting value baked into derived pack fingerprints.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileSettingValue(pub(crate) Box<str>);

/// Key-value execution setting affecting pack semantics and cache isolation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileSetting {
    /// Setting key identifier.
    pub(crate) setting_key: CompileSettingKey,
    /// Canonical setting value text.
    pub(crate) setting_value: CompileSettingValue,
}

/// Number of compiled rules in a physical program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompiledRuleCount(pub(crate) usize);

/// Number of syntax kinds declared in the bound provider vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompiledKindCount(pub(crate) usize);

/// Number of compiled Stage-1 extraction or match clauses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompiledClauseCount(pub(crate) usize);

/// Caller-assigned rule ordinal mapping a compiled stage rule back to its pack slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileRuleOrdinal(pub(crate) usize);

/// Nullability policy for one expected caller-hosted relation column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum HostedNullability {
    /// Every row cell in this column must be non-absent.
    NonNull,
    /// Rows may supply `CompareCell::Absent` in this column.
    Nullable,
}

/// Expected hosted relation name in compile-time schema specifications.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileHostedRelationName(pub(crate) Box<str>);

/// Expected hosted column name in compile-time schema specifications.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileHostedColumnName(pub(crate) Box<str>);

/// Built-in `files` relation and column identifiers supplied once at composition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BuiltinFilesSchemaNames {
    /// Reserved built-in relation name (`files`).
    pub(crate) relation_name: CompileHostedRelationName,
    /// Path column name (`path`).
    pub(crate) path_col: CompileHostedColumnName,
    /// Line count column name (`lines`).
    pub(crate) lines_col: CompileHostedColumnName,
    /// Byte length column name (`bytes`).
    pub(crate) bytes_col: CompileHostedColumnName,
}

/// Expected schema specification for one column of a caller-hosted relation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ExpectedColumnSpec {
    /// Required column identifier at this positional index.
    pub(crate) column_name: CompileHostedColumnName,
    /// Required logical cell type.
    pub(crate) cell_type: CompareCellType,
    /// Required nullability contract.
    pub(crate) nullability: HostedNullability,
}

/// Expected schema specification for one caller-hosted relation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ExpectedHostedSpec {
    /// Required relation identifier.
    pub(crate) relation_name: CompileHostedRelationName,
    /// Required ordered column definitions.
    pub(crate) columns: Box<[ExpectedColumnSpec]>,
}

/// Static provider vocabulary, capability, and identity metadata captured at composition.
#[derive(Clone, Debug)]
pub(crate) struct ProviderCompileMeta {
    /// Logical adapter identifier baked into derived cache fingerprints.
    pub(crate) adapter_id: CompileAdapterId,
    /// Authoritative provider behavioral identity baked into derived cache fingerprints.
    pub(crate) provider_identity: CompileProviderId,
    /// Live syntax-tree vocabulary of the bound provider.
    pub(crate) vocab: WalkVocabulary,
    /// Compile-time capability contract of the bound provider.
    pub(crate) capabilities: ProviderCapabilities,
    /// Canonical module settings baked into derived cache fingerprints.
    pub(crate) module_settings: Vec<CompileSetting>,
    /// Reserved built-in `files` relation and column identifiers.
    pub(crate) builtin_files: BuiltinFilesSchemaNames,
}

/// One RyoQL rule name and source string submitted for Stage-1 pack compilation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StageOneRuleSource {
    /// Canonical rule identifier.
    pub(crate) rule_name: CompileRuleName,
    /// RyoQL rule source text.
    pub(crate) rule_source: CompileRuleSource,
}

/// Input compiling a Stage-1 pack from RyoQL rule sources and settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompileStageOneInput {
    /// Ordered rule sources lowered and compiled into the pack.
    pub(crate) rules: Vec<StageOneRuleSource>,
    /// Ordered key-value execution settings affecting semantics.
    pub(crate) settings: Vec<CompileSetting>,
}

/// Input compiling a Stage-1 pack directly from pre-lowered [`MatchPlan`]s.
#[derive(Clone, Debug)]
pub(crate) struct CompileStageOnePlansInput {
    /// Ordered rule names matching `plans`.
    pub(crate) rule_names: Vec<CompileRuleName>,
    /// Ordered key-value execution settings affecting semantics.
    pub(crate) settings: Vec<CompileSetting>,
    /// Pre-lowered Stage-1 match plans.
    pub(crate) plans: Vec<MatchPlan>,
}

/// One typed Stage-1 query specification paired with its canonical rule identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StageOneBuiltRule {
    /// Canonical rule identifier.
    pub(crate) rule_name: CompileRuleName,
    /// Typed Stage-1 query specification.
    pub(crate) spec: QuerySpec,
}

/// Input compiling a Stage-1 pack directly from typed [`QuerySpec`]s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompileStageOneBuiltInput {
    /// Ordered typed Stage-1 queries.
    pub(crate) rules: Vec<StageOneBuiltRule>,
    /// Ordered key-value execution settings affecting semantics.
    pub(crate) settings: Vec<CompileSetting>,
}

/// Ordered syntax kind name exported from a compiled Stage-1 pack.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompiledKindName(pub(crate) Box<str>);

/// Pure passive compiled Stage-1 executable bundle.
#[derive(Clone, Debug)]
pub(crate) struct CompiledStageOneData {
    /// Physically compiled Stage-1 direct-match program.
    pub(crate) program: DirectProgram,
    /// Internally derived SHA-256 fingerprint.
    pub(crate) fingerprint: DigestBytes,
    /// Sealed provider contract digest binding this pack to its originating provider.
    pub(crate) provider_contract: DigestBytes,
    /// Compiled rule count (`DirectHit::rule.0 < rule_count.0`).
    pub(crate) rule_count: CompiledRuleCount,
    /// Vocabulary syntax kind count (`0` when unbounded).
    pub(crate) kind_count: CompiledKindCount,
    /// Ordered vocabulary syntax kind names indexed by `KindBits`.
    pub(crate) kind_names: Box<[CompiledKindName]>,
}

/// One multi-file rule source with per-rule parameter bindings.
#[derive(Clone, Debug)]
pub(crate) struct MultiRuleSourceInput {
    /// Canonical rule identifier.
    pub(crate) rule_name: CompileRuleName,
    /// RyoQL rule source text.
    pub(crate) rule_source: CompileRuleSource,
    /// Per-rule static parameter bindings.
    pub(crate) bindings: ParameterBindings,
}

/// Input compiling a fused multi-rule 2-stage pack from RyoQL rule sources.
#[derive(Clone, Debug)]
pub(crate) struct CompileMultiPackInput {
    /// Ordered multi-file rule sources and parameter bindings.
    pub(crate) rules: Vec<MultiRuleSourceInput>,
    /// Expected caller-hosted relation schemas validated before Stage-2 execution.
    pub(crate) expected_hosted: Vec<ExpectedHostedSpec>,
}

/// Input compiling a 2-stage executable directly from pre-lowered plans.
#[derive(Clone, Debug)]
pub(crate) struct CompileMultiPlansInput {
    /// Stage-1 ordinary match plans.
    pub(crate) match_plans: Vec<MatchPlan>,
    /// Caller-assigned pack rule ordinals for `match_plans`.
    pub(crate) match_rule_ordinals: Vec<CompileRuleOrdinal>,
    /// Merged Stage-1 extraction plan.
    pub(crate) extract_plan: ExtractPlan,
    /// Stage-2 comparison plans.
    pub(crate) compare_plans: Vec<ComparePlan>,
    /// Caller-assigned pack rule ordinals for `compare_plans`.
    pub(crate) compare_rule_ordinals: Vec<CompileRuleOrdinal>,
    /// Expected caller-hosted relation schemas.
    pub(crate) expected_hosted: Vec<ExpectedHostedSpec>,
}

/// Input compiling a single [`QueryPlan`] into a 2-stage executable.
#[derive(Clone, Debug)]
pub(crate) struct CompileQueryPlanInput {
    /// Lowered single-query plan.
    pub(crate) query_plan: QueryPlan,
    /// Expected caller-hosted relation schemas.
    pub(crate) expected_hosted: Vec<ExpectedHostedSpec>,
}

/// One typed 2-stage multi-file query specification paired with its canonical rule identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MultiBuiltRuleInput {
    /// Canonical rule identifier.
    pub(crate) rule_name: CompileRuleName,
    /// Typed 2-stage multi-file query specification.
    pub(crate) spec: MultiQuerySpec,
}

/// Input compiling a fused multi-rule 2-stage pack directly from typed [`MultiQuerySpec`]s.
#[derive(Clone, Debug)]
pub(crate) struct CompileMultiBuiltInput {
    /// Ordered typed multi-file queries.
    pub(crate) rules: Vec<MultiBuiltRuleInput>,
    /// Expected caller-hosted relation schemas validated before Stage-2 execution.
    pub(crate) expected_hosted: Vec<ExpectedHostedSpec>,
}

/// Compiled Stage-1 ordinary match program presence inside [`CompiledMultiFileData`].
#[derive(Clone, Debug)]
pub(crate) enum CompiledStageOneMatch {
    /// No ordinary Stage-1 match clauses were declared.
    Absent,
    /// Physically compiled Stage-1 ordinary match program.
    Present(Box<DirectProgram>),
}

/// Pure passive compiled 2-stage multi-file executable bundle.
#[derive(Clone, Debug)]
pub(crate) struct CompiledMultiFileData {
    /// Physically compiled ordinary Stage-1 match program when declared.
    pub(crate) stage_one_match: CompiledStageOneMatch,
    /// Mapping from compiled Stage-1 match rule ordinal to caller pack rule ordinal.
    pub(crate) match_rule_ordinals: Box<[CompileRuleOrdinal]>,
    /// Zero-clause `DirectProgram` used for compare-only syntax validation.
    pub(crate) empty_program: DirectProgram,
    /// Physically compiled Stage-1 summary extraction program.
    pub(crate) extract: ExtractProgram,
    /// Physically compiled Stage-2 hash-indexed comparison program.
    pub(crate) compare: CompareProgram,
    /// Mapping from compiled Stage-2 compare rule ordinal to caller pack rule ordinal.
    pub(crate) compare_rule_ordinals: Box<[CompileRuleOrdinal]>,
    /// Expected caller-hosted relation schemas validated before Stage-2 execution.
    pub(crate) expected_hosted: Vec<ExpectedHostedSpec>,
    /// Internally derived SHA-256 fingerprint covering all stages and schemas.
    pub(crate) fingerprint: DigestBytes,
    /// Sealed provider contract digest binding this pack to its originating provider.
    pub(crate) provider_contract: DigestBytes,
    /// Number of Stage-1 extraction clauses compiled.
    pub(crate) extract_clause_count: CompiledClauseCount,
    /// Number of Stage-2 comparison clauses compiled.
    pub(crate) compare_clause_count: CompiledClauseCount,
}

/// Closed instrumentation point vocabulary for compilation operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CompilePoint {
    /// Lower and compile a Stage-1 or 2-stage query pack.
    Compile,
}

impl From<CompilePoint> for PointName {
    fn from(point: CompilePoint) -> Self {
        match point {
            CompilePoint::Compile => instrumentation::point_literal(COMPILE_POINT.as_bytes()),
        }
    }
}
