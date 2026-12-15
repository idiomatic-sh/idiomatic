//! File-anchoring rules and base relation scope checks for rule partitioning.
use super::interface::AnchorsServicePort;
use crate::expansion::service as expansion;
use crate::expansion::types::Steps;
use crate::partition::concepts::anchors::types::{
    AnchorMode, AnchorStatus, BaseScope, HostedFileColumns, ScopeOnly, UnslicedHost,
};
use crate::partition::concepts::columns::service as columns;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::types::BaseUse;
use instrumentation::Instruments;
use ryo_operators::{EdgeKeys, StepNumber};
use ryo_relations::catalog::types::{Relation, RowScope};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, NameText};
use ryo_tree::tree_read::types::Presence;

/// Report whether a cell kind anchors rows to one file under `mode`.
pub(crate) const fn anchors(mode: AnchorMode, kind: CellKind) -> AnchorStatus {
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
pub(crate) fn is_wide_base(steps: &Steps, step: StepNumber, sliced_held: &[Relation]) -> BaseScope {
    let wide = expansion::bases(steps, step).iter().any(|base| match base {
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
pub(crate) fn is_file_hosted(steps: &Steps, step: StepNumber) -> HostedFileColumns {
    let has_file = expansion::bases(steps, step).iter().any(|base| match base {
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
pub(crate) fn all_bases_scope_only(steps: &Steps) -> ScopeOnly {
    let file_inventory = steps.as_ref().file_inventory;
    let mut saw_base = Presence::Absent;
    for place in 0..expansion::calls(steps).len() {
        for base in expansion::bases(steps, StepNumber::from(place)) {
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
pub(crate) fn has_unsliced_host(steps: &Steps, local: &[Locality]) -> UnslicedHost {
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

/// Report whether any named key column on `step` is file-anchored under `mode`.
pub(crate) fn keys_hold(
    steps: &Steps,
    step: StepNumber,
    keys: &[ColumnName],
    mode: AnchorMode,
) -> AnchorStatus {
    let step_shape = expansion::shape(steps, step);
    let held = keys.iter().any(|name| {
        columns::find_column_kind(step_shape, NameText::from(name.as_ref()))
            .is_some_and(|kind| anchors(mode, kind) == AnchorStatus::Anchored)
    });
    if held {
        AnchorStatus::Anchored
    } else {
        AnchorStatus::Free
    }
}

/// Report whether written `EdgeKeys` hold a file-anchored column on `step`.
pub(crate) fn edge_keys_hold(
    steps: &Steps,
    step: StepNumber,
    keys: &EdgeKeys,
    mode: AnchorMode,
) -> AnchorStatus {
    match keys {
        EdgeKeys::Unwritten => AnchorStatus::Free,
        EdgeKeys::Written(names) => keys_hold(steps, step, names, mode),
    }
}

/// Report whether a single named column on `step` is file-anchored under `mode`.
pub(crate) fn column_anchored(
    steps: &Steps,
    step: StepNumber,
    name: NameText<'_>,
    mode: AnchorMode,
) -> AnchorStatus {
    let held = columns::find_column_kind(expansion::shape(steps, step), name)
        .is_some_and(|kind| anchors(mode, kind) == AnchorStatus::Anchored);
    if held {
        AnchorStatus::Anchored
    } else {
        AnchorStatus::Free
    }
}

/// Report whether any column in `step_shape` is file-anchored under `mode`.
pub(crate) fn shape_has_anchor(step_shape: &Shape, mode: AnchorMode) -> AnchorStatus {
    let has = columns::shape_columns(step_shape)
        .iter()
        .any(|col| anchors(mode, col.kind) == AnchorStatus::Anchored);
    if has {
        AnchorStatus::Anchored
    } else {
        AnchorStatus::Free
    }
}

/// Find project-wide catalog bases that could be anchored to the current file.
#[derive(Debug)]
pub(super) struct AnchorsService<I> {
    /// Shared with the partition service.
    instruments: I,
}

impl<I: Instruments> AnchorsService<I> {
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> AnchorsServicePort for AnchorsService<I> {
    /// Collect distinct project-scoped catalog relations in step encounter order.
    fn project_catalog_relations(&self, steps: &Steps) -> Vec<Relation> {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::project_catalog_relations)).into(),
            || {
                let mut relations = Vec::new();
                for place in 0..expansion::calls(steps).len() {
                    for base in expansion::bases(steps, StepNumber::from(place)) {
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
