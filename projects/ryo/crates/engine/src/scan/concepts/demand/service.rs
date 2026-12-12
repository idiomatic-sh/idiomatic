//! Unioning, covering, and resolving whole-relation [`Demand`] values before filling shared
//! per-file `FileFactCache` slots so partial-column optimizations work without under-filling
//! shared tables or caching key-narrowed rows.

use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use ryo_operators::{ColumnSet, Demand};
use ryo_programs::{BoundPrograms, InputSource};
use ryo_relations::Relation;
use ryo_table::ColumnNumber;
use ryo_tree::Presence;
use std::borrow::Cow;

/// Internal whole-relation demand summary for one `BoundPrograms` group before fallback widening.
enum GroupDemand<'a> {
    /// No demand entry in the group referenced `InputSource::Filled(target)`.
    Unknown,
    /// At least one entry referenced `target`, and all of them requested `Demand::Exists`.
    Exists,
    /// Union of column sets required by entries in the group (already widened to all columns if
    /// any entry carried `Demand::Key`).
    Columns(Cow<'a, Demand>),
}

/// Appends any column in `extra` not already present in `acc`.
fn extend_unique_columns(acc: &mut Vec<ColumnNumber>, extra: &[ColumnNumber]) {
    for &col in extra {
        if !acc.contains(&col) {
            acc.push(col);
        }
    }
}

/// Builds a full-width [`Demand::Columns`] covering every column of `target` in `catalog` (or
/// [`Demand::Exists`] if `target` has zero columns).
#[must_use = "Pass the full-width Demand into CatalogFillRequest."]
pub(crate) fn full_columns(catalog: &CatalogSnapshot, target: Relation) -> Demand {
    let width = catalog.kinds(target).len();
    if width == 0_usize {
        return Demand::Exists;
    }
    let cols: Box<[ColumnNumber]> = (0_usize..width)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

/// Ensures a whole-relation cache fill never receives [`Demand::Key`] row narrowing by widening
/// any keyed demand to [`full_columns`].
#[must_use = "Pass the widened Demand into FactAccess::fill."]
pub(crate) fn safe_whole_demand<'a>(
    catalog: &CatalogSnapshot,
    target: Relation,
    demand: &'a Demand,
) -> Cow<'a, Demand> {
    match demand {
        Demand::Key { .. } => Cow::Owned(full_columns(catalog, target)),
        Demand::Columns(_) | Demand::Exists => Cow::Borrowed(demand),
    }
}

/// Reports whether a table filled under `filled` supplies every column required by `needed`.
#[must_use = "Only copy a peer group's cached table when its filled Demand covers the target group."]
pub(crate) fn demand_covers(filled: &Demand, needed: &Demand) -> Presence {
    match needed {
        Demand::Exists => Presence::Present,
        Demand::Columns(needed_cols) => match filled {
            Demand::Columns(filled_cols)
                if needed_cols.0.iter().all(|col| filled_cols.0.contains(col)) =>
            {
                Presence::Present
            }
            Demand::Columns(_) | Demand::Exists | Demand::Key { .. } => Presence::Absent,
        },
        Demand::Key { .. } => Presence::Absent,
    }
}

/// Collects the raw whole-relation demand summary across all `RelationInput`s in `bound` that
/// resolve to `InputSource::Filled(target)`.
fn collect_group_demand<'a>(
    bound: &'a BoundPrograms,
    catalog: &CatalogSnapshot,
    target: Relation,
) -> GroupDemand<'a> {
    let mut saw_match = Presence::Absent;
    let mut borrowed: Option<&'a Demand> = None;
    let mut merged: Option<Vec<ColumnNumber>> = None;

    for entry in ryo_operators::prepare::service::demands(ryo_programs::bound_plan(bound)) {
        if ryo_programs::input(bound, entry.input) != InputSource::Filled(target) {
            continue;
        }
        saw_match = Presence::Present;
        match &entry.demand {
            // `Demand::Key` narrows rows, not columns — widen to all columns of `target`.
            Demand::Key { .. } => {
                return GroupDemand::Columns(Cow::Owned(full_columns(catalog, target)));
            }
            Demand::Exists => {}
            Demand::Columns(cols) => {
                if let Some(acc) = merged.as_mut() {
                    extend_unique_columns(acc, &cols.0);
                } else if let Some(Demand::Columns(first_cols)) = borrowed {
                    if !cols.0.iter().all(|col| first_cols.0.contains(col)) {
                        let mut acc = first_cols.0.to_vec();
                        extend_unique_columns(&mut acc, &cols.0);
                        merged = Some(acc);
                    }
                } else {
                    borrowed = Some(&entry.demand);
                }
            }
        }
    }

    if let Some(acc) = merged {
        GroupDemand::Columns(Cow::Owned(Demand::Columns(ColumnSet(
            acc.into_boxed_slice(),
        ))))
    } else if let Some(first) = borrowed {
        GroupDemand::Columns(Cow::Borrowed(first))
    } else if saw_match == Presence::Present {
        GroupDemand::Exists
    } else {
        GroupDemand::Unknown
    }
}

/// Computes the union of whole-relation column demands across all `RelationInput`s in `bound`
/// that resolve to `target`, widening to [`full_columns`] when no entry matches (unknown) or any
/// entry carries [`Demand::Key`].
#[must_use = "Pass the resolved whole-relation Demand into CatalogFillRequest."]
pub(crate) fn group_whole_demand<'a>(
    bound: &'a BoundPrograms,
    catalog: &CatalogSnapshot,
    target: Relation,
) -> Cow<'a, Demand> {
    match collect_group_demand(bound, catalog, target) {
        GroupDemand::Columns(demand) => demand,
        GroupDemand::Exists => Cow::Borrowed(&Demand::Exists),
        GroupDemand::Unknown => Cow::Owned(full_columns(catalog, target)),
    }
}

/// Resolves the whole-relation [`Demand`] to pass to `FactSource::fill` when populating the shared
/// `FileFactCache` slot for `target`.
///
/// - Widens any [`Demand::Key`] (incoming or in `bound`) to [`full_columns`] so the shared cache
///   never holds key-narrowed rows or missing non-key columns.
/// - Unions `incoming` column requirements with the group's demands so multiple rules reading
///   different column subsets of the same relation in one file never under-fill the cached table.
#[must_use = "Pass the resolved whole-relation Demand into CatalogFillRequest."]
pub(crate) fn resolve_whole_demand<'a>(
    bound: &'a BoundPrograms,
    catalog: &CatalogSnapshot,
    target: Relation,
    incoming: &'a Demand,
) -> Cow<'a, Demand> {
    if matches!(incoming, Demand::Key { .. }) {
        return Cow::Owned(full_columns(catalog, target));
    }
    let group = collect_group_demand(bound, catalog, target);
    let Demand::Columns(extra) = incoming else {
        return match group {
            GroupDemand::Columns(demand) => demand,
            GroupDemand::Exists => Cow::Borrowed(&Demand::Exists),
            GroupDemand::Unknown => Cow::Owned(full_columns(catalog, target)),
        };
    };
    match group {
        GroupDemand::Columns(Cow::Borrowed(demand @ Demand::Columns(group_cols))) => {
            if extra.0.iter().all(|col| group_cols.0.contains(col)) {
                Cow::Borrowed(demand)
            } else {
                let mut merged = group_cols.0.to_vec();
                extend_unique_columns(&mut merged, &extra.0);
                Cow::Owned(Demand::Columns(ColumnSet(merged.into_boxed_slice())))
            }
        }
        GroupDemand::Columns(Cow::Owned(Demand::Columns(group_cols))) => {
            if extra.0.iter().all(|col| group_cols.0.contains(col)) {
                Cow::Owned(Demand::Columns(group_cols))
            } else {
                let mut merged = group_cols.0.into_vec();
                extend_unique_columns(&mut merged, &extra.0);
                Cow::Owned(Demand::Columns(ColumnSet(merged.into_boxed_slice())))
            }
        }
        GroupDemand::Unknown | GroupDemand::Exists | GroupDemand::Columns(_) => {
            Cow::Borrowed(incoming)
        }
    }
}
