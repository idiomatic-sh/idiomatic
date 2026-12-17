//! File-anchoring rules and base relation scope checks for rule partitioning.
use crate::partition::concepts::columns::interface::ColumnsServicePort;

use super::interface::AnchorsServicePort;
use crate::expansion::types::BaseUses;
use crate::expansion::types::Steps;
use crate::partition::concepts::anchors::types::{
    AnchorMode, AnchorStatus, BaseScope, HostedFileColumns, ScopeOnly, UnslicedHost,
};

use crate::partition::concepts::columns::types::Locality;
use crate::partition::types::BaseUse;
use instrumentation::Instruments;
use ryo_operators::operands::types::EdgeKeys;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::Relation;
use ryo_relations::catalog::types::RowScope;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::NameText;
use ryo_tree::tree_read::types::Presence;

/// Find project-wide catalog bases that could be anchored to the current file.
#[derive(Debug)]
pub(super) struct AnchorsService<I, ColumnsOps> {
    /// Selected columns operations.
    columns: ColumnsOps,

    /// Shared with the partition service.
    instruments: I,
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments> AnchorsService<I, ColumnsOps> {
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(columns: ColumnsOps, instruments: I) -> Self {
        Self {
            columns,
            instruments,
        }
    }
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments> AnchorsServicePort
    for AnchorsService<I, ColumnsOps>
{
    fn anchors(&self, mode: AnchorMode, kind: CellKind) -> AnchorStatus {
        anchors(mode, kind)
    }
    fn is_wide_base(&self, steps: &Steps, step: StepNumber, sliced_held: &[Relation]) -> BaseScope {
        is_wide_base(steps, step, sliced_held)
    }
    fn is_file_hosted(&self, steps: &Steps, step: StepNumber) -> HostedFileColumns {
        is_file_hosted(steps, step)
    }
    fn all_bases_scope_only(&self, steps: &Steps) -> ScopeOnly {
        all_bases_scope_only(steps)
    }
    fn has_unsliced_host(&self, steps: &Steps, local: &[Locality]) -> UnslicedHost {
        has_unsliced_host(steps, local)
    }
    fn keys_hold(
        &self,
        steps: &Steps,
        step: StepNumber,
        keys: &[ColumnName],
        mode: AnchorMode,
    ) -> AnchorStatus {
        self.keys_hold(steps, step, keys, mode)
    }
    fn edge_keys_hold(
        &self,
        steps: &Steps,
        step: StepNumber,
        keys: &EdgeKeys,
        mode: AnchorMode,
    ) -> AnchorStatus {
        self.edge_keys_hold(steps, step, keys, mode)
    }
    fn column_anchored(
        &self,
        steps: &Steps,
        step: StepNumber,
        name: NameText<'_>,
        mode: AnchorMode,
    ) -> AnchorStatus {
        self.column_anchored(steps, step, name, mode)
    }
    fn shape_has_anchor(&self, step_shape: &Shape, mode: AnchorMode) -> AnchorStatus {
        self.shape_has_anchor(step_shape, mode)
    }

    /// Collect distinct project-scoped catalog relations in step encounter order.
    fn project_catalog_relations(&self, steps: &Steps) -> Vec<Relation> {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::project_catalog_relations)).into(),
            || {
                let mut relations = Vec::new();
                for place in 0..steps[..].len() {
                    for base in &steps[BaseUses(StepNumber::from(place))] {
                        if let BaseUse::Catalog {
                            relation,
                            scope: RowScope::Project,
                            ..
                        } = base
                            && !relations.contains(relation)
                        {
                            relations.push(*relation);
                        }
                    }
                }
                relations
            },
        )
    }
}

/// Report whether a cell kind anchors rows to one file under `mode`.
const fn anchors(mode: AnchorMode, kind: CellKind) -> AnchorStatus {
    match (mode, kind) {
        (AnchorMode::Ordinary, CellKind::Node | CellKind::File | CellKind::Span)
        | (AnchorMode::Sliced, CellKind::Node | CellKind::File) => AnchorStatus::Anchored,
        (AnchorMode::Ordinary, CellKind::Symbol | CellKind::Number | CellKind::Flag)
        | (
            AnchorMode::Sliced,
            CellKind::Span | CellKind::Symbol | CellKind::Number | CellKind::Flag,
        ) => AnchorStatus::Free,
    }
}

/// Report whether a base step is project-wide under the given excluded held set.
fn is_wide_base(steps: &Steps, step: StepNumber, sliced_held: &[Relation]) -> BaseScope {
    let wide = steps[BaseUses(step)].iter().any(|base| match base {
        BaseUse::Catalog {
            relation,
            scope: RowScope::Project,
            ..
        } => !sliced_held.contains(relation),
        BaseUse::Hosted { .. } => true,
        BaseUse::Catalog {
            scope: RowScope::File,
            ..
        }
        | BaseUse::Declared(_)
        | BaseUse::Observation(_) => false,
    });
    if wide {
        BaseScope::Wide
    } else {
        BaseScope::Local
    }
}

/// Report whether a base step is a hosted table carrying at least one file column.
fn is_file_hosted(steps: &Steps, step: StepNumber) -> HostedFileColumns {
    let has_file = steps[BaseUses(step)].iter().any(|base| match base {
        BaseUse::Hosted { file_columns, .. } => !file_columns.is_empty(),
        BaseUse::Catalog { .. } | BaseUse::Declared(_) | BaseUse::Observation(_) => false,
    });
    if has_file {
        HostedFileColumns::HasFileColumn
    } else {
        HostedFileColumns::NoFileColumn
    }
}

/// Report whether every base in `steps` is project-held, hosted, or `filesystem.file`.
fn all_bases_scope_only(steps: &Steps) -> ScopeOnly {
    let file_inventory = steps.as_ref().file_inventory;
    let mut saw_base = Presence::Absent;
    for place in 0..steps[..].len() {
        for base in &steps[BaseUses(StepNumber::from(place))] {
            saw_base = Presence::Present;
            let scope_base = match base {
                BaseUse::Hosted { .. }
                | BaseUse::Catalog {
                    scope: RowScope::Project,
                    ..
                } => true,
                BaseUse::Catalog { relation, .. } => file_inventory == Some(*relation),
                BaseUse::Declared(_) | BaseUse::Observation(_) => false,
            };
            if !scope_base {
                return ScopeOnly::No;
            }
        }
    }
    if saw_base == Presence::Present {
        ScopeOnly::Yes
    } else {
        ScopeOnly::No
    }
}

/// Report whether any file-hosted base remains cross-file under `local`.
fn has_unsliced_host(steps: &Steps, local: &[Locality]) -> UnslicedHost {
    let present = local.iter().enumerate().any(|(place, &loc)| {
        loc == Locality::Wide
            && is_file_hosted(steps, StepNumber::from(place)) == HostedFileColumns::HasFileColumn
    });
    if present {
        UnslicedHost::Present
    } else {
        UnslicedHost::Absent
    }
}

impl<ColumnsOps: ColumnsServicePort, I: Instruments> AnchorsService<I, ColumnsOps> {
    /// Report whether any named key column on `step` is file-anchored under `mode`.
    fn keys_hold(
        &self,
        steps: &Steps,
        step: StepNumber,
        keys: &[ColumnName],
        mode: AnchorMode,
    ) -> AnchorStatus {
        let step_shape = &steps[step];
        let held = keys.iter().any(|name| {
            self.columns
                .find_column_kind(step_shape, NameText::from(name.as_ref()))
                .ok()
                .is_some_and(|kind| anchors(mode, kind) == AnchorStatus::Anchored)
        });
        if held {
            AnchorStatus::Anchored
        } else {
            AnchorStatus::Free
        }
    }
    /// Report whether written `EdgeKeys` hold a file-anchored column on `step`.
    fn edge_keys_hold(
        &self,
        steps: &Steps,
        step: StepNumber,
        keys: &EdgeKeys,
        mode: AnchorMode,
    ) -> AnchorStatus {
        match keys {
            EdgeKeys::Unwritten => AnchorStatus::Free,
            EdgeKeys::Written(names) => self.keys_hold(steps, step, names, mode),
        }
    }
    /// Report whether a single named column on `step` is file-anchored under `mode`.
    fn column_anchored(
        &self,
        steps: &Steps,
        step: StepNumber,
        name: NameText<'_>,
        mode: AnchorMode,
    ) -> AnchorStatus {
        let held = self
            .columns
            .find_column_kind(&steps[step], name)
            .ok()
            .is_some_and(|kind| anchors(mode, kind) == AnchorStatus::Anchored);
        if held {
            AnchorStatus::Anchored
        } else {
            AnchorStatus::Free
        }
    }
    /// Report whether any column in `step_shape` is file-anchored under `mode`.
    fn shape_has_anchor(&self, step_shape: &Shape, mode: AnchorMode) -> AnchorStatus {
        let has = self
            .columns
            .shape_columns(step_shape)
            .iter()
            .any(|col| anchors(mode, col.kind) == AnchorStatus::Anchored);
        if has {
            AnchorStatus::Anchored
        } else {
            AnchorStatus::Free
        }
    }
}
