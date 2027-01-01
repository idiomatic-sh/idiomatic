//! Plain data types exchanged across `CompileServicePort`.

use super::constants::COMPILE_POINT;
use instrumentation::PointName;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::{Flag, ProviderCapabilities};
use ryo_operators::compare::schema::{EvalProgram, ExtractProgram};
use ryo_operators::direct_match::schema::DirectProgram;
use ryo_plan::compare_plan::types::{
    CompareCellType, ExtractPlan, RelationColumnSchema, RelationSchema,
};
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_plan::query_builder::schema::{ExtractClauseSpec, MultiQuerySpec, QuerySpec};
use ryo_relations::description::types::{
    FieldWord, FixedName, KindVocabulary, KindWord, LanguageName, WordText,
};
use ryo_relations::table::types::Count;

/// Raw 32-byte SHA-256 content digest derived internally for a compiled pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DigestBytes(pub(crate) [u8; 32]);

/// Zero-based index into the engine's registered languages slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileLanguageIndex(pub(crate) usize);

/// Canonical language name registered on the engine (e.g. derived from `provider_identity()`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileLanguageName(pub(crate) Box<str>);

/// Authoritative provider behavioral identity baked into derived pack fingerprints.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileProviderId(pub(crate) Box<str>);

/// Canonical rule identifier submitted for compilation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileRuleName(pub(crate) Box<str>);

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

/// Number of compiled extraction or comparison clauses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompiledClauseCount(pub(crate) usize);

/// Caller-assigned rule ordinal mapping a compiled stage rule back to its pack slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompileRuleOrdinal(pub(crate) usize);

/// Reserved built-in relation identifier (`files`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BuiltinRelationName(pub(crate) Box<str>);

/// Reserved built-in column identifier (`path`, `lines`, `bytes`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BuiltinColumnName(pub(crate) Box<str>);

/// Built-in `files` relation and column identifiers supplied once at composition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BuiltinFilesSchemaNames {
    /// Reserved built-in relation name (`files`).
    pub(crate) relation_name: BuiltinRelationName,
    /// Path column name (`path`).
    pub(crate) path_col: BuiltinColumnName,
    /// Line count column name (`lines`).
    pub(crate) lines_col: BuiltinColumnName,
    /// Byte length column name (`bytes`).
    pub(crate) bytes_col: BuiltinColumnName,
}

/// Static provider vocabulary, capability, and identity metadata captured at composition.
#[derive(Clone, Debug)]
pub(crate) struct ProviderCompileMeta {
    /// Canonical registered language name baked into derived cache fingerprints.
    pub(crate) language_name: CompileLanguageName,
    /// Authoritative provider behavioral identity baked into derived cache fingerprints.
    pub(crate) provider_identity: CompileProviderId,
    /// Live syntax-tree vocabulary of the bound provider.
    pub(crate) vocab: WalkVocabulary,
    /// Compile-time capability contract of the bound provider.
    pub(crate) capabilities: ProviderCapabilities,
}

/// Input compiling a Stage-1 pack directly from pre-lowered [`MatchPlan`]s on language 0.
#[derive(Clone, Debug)]
pub(crate) struct CompilePlansPackInput {
    /// Ordered rule names matching `plans`.
    pub(crate) rule_names: Vec<CompileRuleName>,
    /// Ordered key-value execution settings affecting semantics.
    pub(crate) settings: Vec<CompileSetting>,
    /// Pre-lowered Stage-1 match plans.
    pub(crate) plans: Vec<MatchPlan>,
}

/// One typed unified query specification paired with its canonical rule identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompileRuleInput {
    /// Canonical rule identifier.
    pub(crate) rule_name: CompileRuleName,
    /// Typed unified single-file or cross-file query specification.
    pub(crate) spec: MultiQuerySpec,
}

/// Input compiling a unified rule pack directly from typed [`MultiQuerySpec`]s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompileBuiltPackInput {
    /// Ordered typed query specifications.
    pub(crate) rules: Vec<CompileRuleInput>,
    /// Ordered key-value execution settings affecting semantics.
    pub(crate) settings: Vec<CompileSetting>,
}

/// Ordered syntax kind name exported from a compiled pack.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompiledKindName(pub(crate) Box<str>);

/// Compiled Stage-1 ordinary match program presence for one language.
#[derive(Clone, Debug)]
pub(crate) enum CompiledStageOneMatch {
    /// No ordinary Stage-1 match clauses were declared for this language.
    Absent,
    /// Physically compiled Stage-1 ordinary match program.
    Present(Box<DirectProgram>),
}

/// Per-language compiled Stage-1 match and extraction executables inside a unified pack.
#[derive(Clone, Debug)]
pub(crate) struct CompiledLanguageData {
    /// Index into the engine's registered languages list.
    pub(crate) language_index: CompileLanguageIndex,
    /// Physically compiled ordinary Stage-1 match program when declared.
    pub(crate) stage_one_match: CompiledStageOneMatch,
    /// Mapping from compiled Stage-1 match rule ordinal to caller pack rule ordinal.
    pub(crate) match_rule_ordinals: Box<[CompileRuleOrdinal]>,
    /// Zero-clause `DirectProgram` used for extract/compare-only syntax validation.
    pub(crate) empty_program: DirectProgram,
    /// Whether Stage-1 extraction has at least one compiled clause for this language.
    pub(crate) has_extract: Flag,
    /// Physically compiled Stage-1 summary extraction program for this language.
    pub(crate) extract: ExtractProgram,
    /// Ordered vocabulary syntax kind names indexed by `KindBits`.
    pub(crate) kind_names: Box<[CompiledKindName]>,
}

/// Closed physical execution plan distinguishing zero-overhead single-file from unified packs.
#[derive(Clone, Debug)]
pub(crate) enum CompiledPackExecution {
    /// Pure single-file, single-language executable running on the zero-overhead warm-cached lane.
    SingleFile {
        /// Physically compiled Stage-1 direct-match program.
        program: Box<DirectProgram>,
        /// Ordered vocabulary syntax kind names indexed by `KindBits`.
        kind_names: Box<[CompiledKindName]>,
    },
    /// Unified multi-language and/or cross-file (extract + compare) executable.
    Unified {
        /// Per-language compiled Stage-1 match and extraction executables.
        languages: Box<[CompiledLanguageData]>,
        /// Physically compiled Stage-2 hash-indexed comparison program.
        compare: EvalProgram,
        /// Mapping from compiled Stage-2 compare rule ordinal to caller pack rule ordinal.
        compare_rule_ordinals: Box<[CompileRuleOrdinal]>,
    },
}

/// Pure passive compiled unified executable bundle.
#[derive(Clone, Debug)]
pub(crate) struct CompiledPackData {
    /// Closed physical execution plan (`SingleFile` fast path vs `Unified` multi-language/cross-file).
    pub(crate) execution: CompiledPackExecution,
    /// Internally derived SHA-256 fingerprint covering all languages, rules, settings, and plans.
    pub(crate) fingerprint: DigestBytes,
    /// Sealed provider contract digest binding this pack to its originating language set.
    pub(crate) provider_contract: DigestBytes,
    /// Total pack rule count (`DirectHit::rule.0 < rule_count.0`).
    pub(crate) rule_count: CompiledRuleCount,
    /// Vocabulary syntax kind count (`0` when unbounded or multi-language).
    pub(crate) kind_count: CompiledKindCount,
    /// Total number of Stage-1 extraction clauses compiled across all languages.
    pub(crate) extract_clause_count: CompiledClauseCount,
    /// Total number of Stage-2 comparison clauses compiled.
    pub(crate) compare_clause_count: CompiledClauseCount,
}

/// Closed instrumentation point vocabulary for compilation operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CompilePoint {
    /// Lower and compile a unified query pack.
    Compile,
}

impl From<CompilePoint> for PointName {
    fn from(point: CompilePoint) -> Self {
        match point {
            CompilePoint::Compile => instrumentation::point_literal(COMPILE_POINT.as_bytes()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct OwnedRelationKey(pub(super) Box<str>);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct LanguageKey<'a>(pub(super) &'a str);

#[derive(Clone, Copy)]
pub(super) struct DigestDomain(pub(super) &'static [u8]);

#[derive(Clone)]
pub(super) enum RouteError {
    Unknown(CompileLanguageName),
    Ambiguous,
}

#[derive(Clone, Copy)]
pub(super) enum PackPlanStage {
    Pattern,
    Compare,
}

pub(super) struct PreparedLanguage {
    pub(super) meta: ProviderCompileMeta,
    pub(super) vocab: KindVocabulary,
    pub(super) node_count: Count,
}

impl From<ProviderCompileMeta> for PreparedLanguage {
    fn from(mut meta: ProviderCompileMeta) -> Self {
        let grammar = std::mem::take(&mut meta.vocab.grammar);
        let node_count = meta.vocab.node_kinds;
        let vocab = KindVocabulary {
            grammar,
            roots: meta
                .vocab
                .roots
                .iter()
                .map(|w| KindWord::from(w.0.to_owned()))
                .collect(),
            language: LanguageName::from(meta.language_name.0.as_ref().to_owned()),
            kinds: meta
                .vocab
                .kinds
                .0
                .iter()
                .map(|w| KindWord::from(w.0.to_owned()))
                .collect(),
            fields: meta
                .vocab
                .fields
                .0
                .iter()
                .map(|w| FieldWord::from(w.0.to_owned()))
                .collect(),
            fixed: meta
                .vocab
                .fixed
                .0
                .iter()
                .map(|w| FixedName::from(w.0.to_owned()))
                .collect(),
        };
        Self {
            meta,
            vocab,
            node_count,
        }
    }
}

impl From<&BuiltinFilesSchemaNames> for RelationSchema {
    fn from(b: &BuiltinFilesSchemaNames) -> Self {
        let col = |name: &BuiltinColumnName, cell_type| RelationColumnSchema {
            name: WordText::from(name.0.as_ref()),
            cell_type,
        };
        Self {
            name: WordText::from(b.relation_name.0.as_ref()),
            columns: vec![
                col(&b.path_col, CompareCellType::File),
                col(&b.lines_col, CompareCellType::Number),
                col(&b.bytes_col, CompareCellType::Number),
            ],
        }
    }
}

impl From<&PreparedLanguage> for Box<[CompiledKindName]> {
    fn from(lang: &PreparedLanguage) -> Self {
        lang.meta
            .vocab
            .kinds
            .0
            .iter()
            .map(|k| CompiledKindName(Box::from(k.0)))
            .collect()
    }
}

pub(super) struct LangPartition {
    pub(super) match_specs: Vec<QuerySpec>,
    pub(super) match_ordinals: Vec<CompileRuleOrdinal>,
    pub(super) extracts: Vec<ExtractClauseSpec>,
    pub(super) extract_ordinals: Vec<CompileRuleOrdinal>,
}

impl From<CompileLanguageIndex> for LangPartition {
    fn from(_: CompileLanguageIndex) -> Self {
        Self {
            match_specs: Vec::new(),
            match_ordinals: Vec::new(),
            extracts: Vec::new(),
            extract_ordinals: Vec::new(),
        }
    }
}

pub(super) struct PartitionedPack {
    pub(super) rule_names: Vec<CompileRuleName>,
    pub(super) settings: Vec<CompileSetting>,
    pub(super) partitions: Vec<LangPartition>,
    pub(super) compare_specs: Vec<MultiQuerySpec>,
    pub(super) compare_ordinals: Vec<CompileRuleOrdinal>,
}

pub(super) enum NamedExcludeTarget {
    None,
    Sole(CompileLanguageIndex),
    Multiple,
}

pub(super) struct LoweredLangArtifacts {
    pub(super) compiled: CompiledLanguageData,
    pub(super) match_plans: Vec<MatchPlan>,
    pub(super) extract_plan: ExtractPlan,
}
