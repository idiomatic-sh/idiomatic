//! Freeze catalog shape and syntax metadata once for sharing across all workers.
use super::interface::CatalogSnapshotServicePort;
use super::types::{CapturedExtent, CapturedName, CapturedShape, CatalogView};
use crate::scan::concepts::file_relations::types::{
    CatalogRelationInfo, CatalogSnapshot, EngineRelationKind,
};
use crate::scan::types::ScanPoint;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::catalog::schema::{
    FilesystemExecutable, FilesystemFile, FilesystemLine, FilesystemLineCount,
    FilesystemReadFailure,
};
use ryo_relations::catalog::types::{
    Expansions, FactForm, NameRef, NodeExtent, Relation, RelationLookup, RowScope, TreeReading,
};
use ryo_relations::cells::interface::RelationsItem as _;
use ryo_relations::description::types::RelationName;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};
use std::sync::OnceLock;
/// Classifies an engine filesystem relation from its typed catalog item and column kinds
/// without naming `Relation::*` variants or reaching for concrete `DescriptionService`.
fn classify_engine_relation(relation: Relation, kinds: &[CellKind]) -> Option<EngineRelationKind> {
    if relation == FilesystemFile::RELATION && kinds == [CellKind::File] {
        Some(EngineRelationKind::File)
    } else if relation == FilesystemExecutable::RELATION
        && kinds == [CellKind::File, CellKind::Flag]
    {
        Some(EngineRelationKind::Executable)
    } else if relation == FilesystemLine::RELATION
        && kinds
            == [
                CellKind::File,
                CellKind::Number,
                CellKind::Span,
                CellKind::Symbol,
            ]
    {
        Some(EngineRelationKind::Line)
    } else if relation == FilesystemLineCount::RELATION
        && kinds == [CellKind::File, CellKind::Number]
    {
        Some(EngineRelationKind::LineCount)
    } else if relation == FilesystemReadFailure::RELATION
        && kinds == [CellKind::File, CellKind::Symbol, CellKind::Span]
    {
        Some(EngineRelationKind::ReadFailure)
    } else {
        None
    }
}

/// Catalog for resolving named relations and freezing worker metadata.
#[derive(Debug)]
pub(super) struct CatalogSnapshotService<Cat, I> {
    /// Source of immutable relation definitions.
    catalog: Cat,
    /// Recorder used when freezing those definitions.
    instruments: I,
}
impl<Cat, I> CatalogSnapshotService<Cat, I>
where
    Cat: Catalog,
    I: Instruments,
{
    /// Bind the catalog and recorder at scan construction.
    pub(super) const fn new(catalog: Cat, instruments: I) -> Self {
        Self {
            catalog,
            instruments,
        }
    }
}
impl<Cat: Catalog, I: Instruments> CatalogSnapshotServicePort for CatalogSnapshotService<Cat, I> {
    /// Capture relation metadata once for all workers in a scan.
    fn capture(&self) -> CatalogSnapshot {
        self.instruments
            .measure(ScanPoint::ShareCatalog.into(), || {
                let catalog = &self.catalog;
                let all = catalog.all();
                let mut by_relation = FxHashMap::default();
                for &rel in all {
                    let number = catalog.number_of(rel);
                    let name = catalog.name(rel);
                    let cols = catalog.columns(rel);
                    let kinds = catalog.kinds(rel);
                    let fact_form = catalog.fact_form(rel);
                    let scope = catalog.scope_of(rel);
                    let tree_reading = catalog.tree_reading(rel);
                    let column_names: Box<[NameRef<'static>]> =
                        cols.iter().map(|&col| catalog.column_name(col)).collect();
                    let (extent_included, extent_excluded) = match fact_form {
                        FactForm::NodeTable(extent) => (
                            Some(catalog.effective_extent(extent, Expansions::Included)),
                            Some(catalog.effective_extent(extent, Expansions::Excluded)),
                        ),
                        FactForm::Filled { .. } => (None, None),
                    };
                    let engine_kind = classify_engine_relation(rel, kinds);
                    let _old = by_relation.insert(
                        rel,
                        CatalogRelationInfo {
                            number,
                            name,
                            column_names,
                            kinds,
                            fact_form,
                            scope,
                            tree_reading,
                            extent_included,
                            extent_excluded,
                            engine_kind,
                            shape: OnceLock::new(),
                        },
                    );
                }
                CatalogSnapshot { all, by_relation }
            })
    }

    /// Resolve a project relation in the same catalog as the snapshot.
    fn relation_named(&self, name: NameRef<'_>) -> RelationLookup {
        self.catalog.relation_named(name)
    }
}

impl From<(&CatalogSnapshot, Relation)> for CatalogView {
    fn from((catalog, relation): (&CatalogSnapshot, Relation)) -> Self {
        let entry = catalog.by_relation.get(&relation);
        Self {
            number: entry.map_or(Count::from(usize::MAX), |relation_info| {
                relation_info.number
            }),
            kinds: entry.map_or(&[], |relation_info| relation_info.kinds),
            scope: entry.map_or(RowScope::File, |relation_info| relation_info.scope),
            tree_reading: entry.map_or(TreeReading::Filled, |relation_info| {
                relation_info.tree_reading
            }),
            engine_kind: entry.and_then(|relation_info| relation_info.engine_kind),
            fact_form: entry.map(|relation_info| relation_info.fact_form),
        }
    }
}

impl<'a> From<(&'a CatalogSnapshot, Relation)> for CapturedShape<'a> {
    fn from((catalog, relation): (&'a CatalogSnapshot, Relation)) -> Self {
        Self(catalog.by_relation.get(&relation).map(|relation_info| {
            relation_info.shape.get_or_init(|| {
                let cols: Vec<ShapeColumn> = relation_info
                    .column_names
                    .iter()
                    .zip(relation_info.kinds.iter().copied())
                    .map(|(&name, kind)| ShapeColumn {
                        name: ColumnName::from(<&str>::from(name).to_owned()),
                        kind,
                    })
                    .collect();
                Shape::from(cols)
            })
        }))
    }
}

impl From<(&CatalogSnapshot, Relation)> for CapturedName {
    fn from((catalog, relation): (&CatalogSnapshot, Relation)) -> Self {
        Self(
            catalog.by_relation.get(&relation).map(|relation_info| {
                RelationName::from(<&str>::from(relation_info.name).to_owned())
            }),
        )
    }
}

impl From<(&CatalogSnapshot, Relation, Expansions)> for CapturedExtent {
    fn from((catalog, relation, expansions): (&CatalogSnapshot, Relation, Expansions)) -> Self {
        Self(
            catalog
                .by_relation
                .get(&relation)
                .and_then(|relation_info| match expansions {
                    Expansions::Included => relation_info.extent_included,
                    Expansions::Excluded => relation_info.extent_excluded,
                })
                .unwrap_or(NodeExtent::Own),
        )
    }
}
