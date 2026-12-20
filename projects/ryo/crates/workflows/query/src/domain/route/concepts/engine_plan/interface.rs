//! Contract for pure language preparation, rule-pack grouping, slot scheduling, and shard
//! routing.

use super::types::{
    EnabledRuleSelection, NotesRequirement, OwnedRulePacks, OwnedScanTargets, PreparedLanguage,
    PreparedLanguages, RouteFileLength, RoutedShards, RoutingPolicy, ScreenLanguages,
    SelectedRuleFiles, SliceCandidateOrdinals, SlotExecutionPlan,
};
use crate::domain::admit::types::{AdmittedRuleSpec, ResolvedSourceLanguage, RuleObservations};
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::cross_file::types::ProjectReach;
use ryo_engine::scan::types::{FileLanguage, ScanBinding, ScanCounters, SelectionNumber};
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_programs::load::types::Programs;
use ryo_table::table::types::Count;

/// Pure engine-plan preparation, rule-pack grouping, slot scheduling, and shard routing.
pub(crate) trait EnginePlanServicePort: Send + Sync {
    /// Bind the linked languages port for operations that inspect linked language connections.
    type Languages<'a, L>: From<(&'a Self, &'a L)> + LanguagePlanServicePort
    where
        Self: 'a,
        L: LanguagePortServicePort + 'a;

    /// Groups one slot's admitted rules by shared
    /// [`ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog`] into owned packs.
    fn build_rule_packs(
        &self,
        specs: &[AdmittedRuleSpec],
        observations: &[RuleObservations],
    ) -> OwnedRulePacks;

    /// Collects rule ordinals whose lowered plan proved per-file project slicing
    /// (`LayoutUse::Proved`) and whose ordinary cut would otherwise require cross-file evaluation.
    fn slice_candidate_ordinals(
        &self,
        rule_count: Count,
        programs: &Programs,
    ) -> SliceCandidateOrdinals;

    /// Builds scan bindings and cross-file schedule for one admitted slot with explicit
    /// [`RowKeeping`] policy (`OnePerKey` for lint findings, `EveryRow` for tabular rows).
    fn build_slot_plan_with_keeping(
        &self,
        rule_count: Count,
        programs: &Programs,
        project_reach: &[ProjectReach],
        rows: RowKeeping,
    ) -> SlotExecutionPlan;

    /// Computes interned per-file enabled-rule selections and packs files into deterministic
    /// weighted worker shards with explicit [`RoutingPolicy`].
    fn build_routed_shards_with_keeping(
        &self,
        file_lengths: &[RouteFileLength],
        specs: &[AdmittedRuleSpec],
        selected_per_rule: &[SelectedRuleFiles],
        programs: &Programs,
        scan_bindings: &[ScanBinding],
        policy: &RoutingPolicy<'_>,
    ) -> RoutedShards;

    /// Builds per-language [`super::types::OwnedScanTarget`] entries in deterministic order, binding only the
    /// sorted, deduplicated union of bindings enabled on at least one file of each present
    /// [`FileLanguage`].
    fn build_scan_targets(
        &self,
        present_languages: &[FileLanguage],
        selection_per_file: &[SelectionNumber],
        selections: &[EnabledRuleSelection],
        notes: NotesRequirement,
    ) -> OwnedScanTargets;

    /// Accumulates one file's [`ScanCounters`] into a shard total.
    fn accumulate_scan_counters(&self, total: &mut ScanCounters, delta: ScanCounters);
}

/// Language-aware engine-plan operations bound to a borrowed [`LanguagePortServicePort`].
pub(crate) trait LanguagePlanServicePort {
    /// Builds prepared language metadata from the bound linked language connections.
    fn prepare_languages(&self) -> PreparedLanguages;

    /// Recognizes which linked language claims `path` under `source_language`.
    fn file_language_for(
        &self,
        path: SourcePath<'_>,
        source_language: ResolvedSourceLanguage,
    ) -> FileLanguage;

    /// Builds per-language [`ryo_engine::screen::types::ScreenLanguage`] views for `ScanPreparationServicePort::share`.
    fn build_screen_languages<'p>(
        &self,
        prepared_languages: &'p [PreparedLanguage],
    ) -> ScreenLanguages<'p>;
}
