//! File-anchoring rules and base relation scope checks for rule partitioning.

use crate::expansion::types::Steps;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::anchors::types::AnchorStatus;
use crate::partition::concepts::anchors::types::BaseScope;
use crate::partition::concepts::anchors::types::HostedFileColumns;
use crate::partition::concepts::anchors::types::ProjectRelations;
use crate::partition::concepts::anchors::types::ScopeOnly;
use crate::partition::concepts::anchors::types::UnslicedHost;
use crate::partition::concepts::columns::types::Locality;
use ryo_operators::operands::types::EdgeKeys;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::NameText;

/// File-anchoring rules and base relation scope checks for rule partitioning.
pub trait AnchorsServicePort: Send + Sync {
    /// Report whether a cell kind anchors rows to one file under `mode`.
    fn anchors(&self, mode: AnchorMode, kind: CellKind) -> AnchorStatus;
    /// Report whether a base step is project-wide under the given excluded held set.
    fn is_wide_base(&self, steps: &Steps, step: StepNumber, sliced_held: &[Relation]) -> BaseScope;
    /// Report whether a base step is a hosted table carrying at least one file column.
    fn is_file_hosted(&self, steps: &Steps, step: StepNumber) -> HostedFileColumns;
    /// Report whether every base in `steps` is project-held, hosted, or `filesystem.file`.
    fn all_bases_scope_only(&self, steps: &Steps) -> ScopeOnly;
    /// Report whether any file-hosted base remains cross-file under `local`.
    fn has_unsliced_host(&self, steps: &Steps, local: &[Locality]) -> UnslicedHost;
    /// Report whether any named key column on `step` is file-anchored under `mode`.
    fn keys_hold(
        &self,
        steps: &Steps,
        step: StepNumber,
        keys: &[ColumnName],
        mode: AnchorMode,
    ) -> AnchorStatus;
    /// Report whether written `EdgeKeys` hold a file-anchored column on `step`.
    fn edge_keys_hold(
        &self,
        steps: &Steps,
        step: StepNumber,
        keys: &EdgeKeys,
        mode: AnchorMode,
    ) -> AnchorStatus;
    /// Report whether a single named column on `step` is file-anchored under `mode`.
    fn column_anchored(
        &self,
        steps: &Steps,
        step: StepNumber,
        name: NameText<'_>,
        mode: AnchorMode,
    ) -> AnchorStatus;
    /// Report whether any column in `step_shape` is file-anchored under `mode`.
    fn shape_has_anchor(&self, step_shape: &Shape, mode: AnchorMode) -> AnchorStatus;

    /// Collect distinct project-scoped catalog relations in step encounter order.
    fn project_catalog_relations(&self, steps: &Steps) -> ProjectRelations;
}
