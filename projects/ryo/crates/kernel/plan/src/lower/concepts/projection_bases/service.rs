//! Base resolution, native column projection, and logical program assembly helpers.

use super::interface::ProjectionBasesServicePort;
use crate::expansion::types::PlanRelation;
use crate::expansion::types::RelationSource;
use crate::lower::concepts::projection_bases::types::CatalogBaseInfo;
use crate::lower::concepts::projection_bases::types::NodeCall;
use crate::lower::concepts::projection_bases::types::OwnedInput;
use crate::lower::concepts::projection_bases::types::ResolvedWorkerBase;
use crate::lower::concepts::projection_bases::types::WorkerBaseLookup;
use crate::lower::constants::EDGES_COLUMNS;
use crate::lower::constants::PLACES_COLUMNS;
use crate::lower::constants::TOKEN_LINKS_COLUMNS;
use crate::lower::types::MergeKeys;
use crate::lower::types::Plan;
use crate::lower::types::WorkerRule;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::BoundObservationPlace;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::TreeForm;
use ryo_operators::prepare::types::TreeInput;
use ryo_operators::steps::types::RelationInput;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::NameRef;
use ryo_relations::catalog::types::Relation;
use ryo_relations::catalog::types::TreeReading;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::NameText;
use ryo_table::table::types::TableOrdinal;

/// Build the [`OwnedInput`] for a catalog relation from pre-resolved [`CatalogBaseInfo`].
fn catalog_owned_input(
    rel_input: RelationInput,
    rel: Relation,
    shape: &Shape,
    info: &CatalogBaseInfo,
) -> OwnedInput {
    match info.reading {
        TreeReading::Nodes => OwnedInput::Tree {
            relation: rel_input,
            catalog: rel,
            slot: info.slot,
            form: TreeForm::Elements,
            columns: project_node_columns(&info.node_columns, shape),
        },
        TreeReading::Edges => OwnedInput::Tree {
            relation: rel_input,
            catalog: rel,
            slot: info.slot,
            form: TreeForm::Edges,
            columns: project_named_columns(EDGES_COLUMNS, shape),
        },
        TreeReading::Places => OwnedInput::Tree {
            relation: rel_input,
            catalog: rel,
            slot: info.slot,
            form: TreeForm::Places,
            columns: project_named_columns(PLACES_COLUMNS, shape),
        },
        TreeReading::TokenLinks => OwnedInput::Tree {
            relation: rel_input,
            catalog: rel,
            slot: info.slot,
            form: TreeForm::TokenLinks,
            columns: project_named_columns(TOKEN_LINKS_COLUMNS, shape),
        },
        TreeReading::Filled => OwnedInput::Catalog {
            input: rel_input,
            relation: rel,
            slot: info.slot,
        },
    }
}

/// Resolve one non-catalog or supplied `Base(rel_input)`, or identify the catalog [`Relation`] to look up.
fn resolve_non_catalog_base(
    plan: &Plan,
    worker_rule: &WorkerRule,
    rel_input: RelationInput,
) -> WorkerBaseLookup {
    let rel_idx = usize::try_from(u32::from(rel_input)).unwrap_or(0);
    let Some(relation) = plan.relations.get(rel_idx) else {
        return WorkerBaseLookup::Resolved(ResolvedWorkerBase {
            owned: OwnedInput::Relation(rel_input),
            shape: Shape::from(Vec::new()),
        });
    };
    if let Some(given) = worker_rule
        .given
        .iter()
        .find(|base| base.relation == rel_input)
    {
        let alias_idx = usize::try_from(u32::from(given.alias)).unwrap_or(0);
        return WorkerBaseLookup::Resolved(ResolvedWorkerBase {
            owned: OwnedInput::Supplied(InputNumber::from(alias_idx)),
            shape: relation.shape.clone(),
        });
    }
    let owned = match relation.source {
        RelationSource::Catalog(relation_id) => {
            return WorkerBaseLookup::Catalog {
                relation: relation_id,
                shape: relation.shape.clone(),
            };
        }
        RelationSource::Declared => OwnedInput::Relation(rel_input),
        RelationSource::Hosted(host) => OwnedInput::Hosted(host),
        RelationSource::Observation(obs_id) => OwnedInput::Observation {
            rule: worker_rule.rule,
            input: obs_id,
        },
    };
    WorkerBaseLookup::Resolved(ResolvedWorkerBase {
        owned,
        shape: relation.shape.clone(),
    })
}

/// Project a node relation's columns onto its native catalog column order.
fn project_node_columns(native: &[NameRef<'_>], target: &Shape) -> Vec<ColumnNumber> {
    target
        .as_ref()
        .iter()
        .enumerate()
        .map(|(fallback, col)| {
            let idx = native
                .iter()
                .position(|&name| <&str>::from(name) == col.name.as_ref())
                .unwrap_or(fallback);
            ColumnNumber::from(TableOrdinal::from_index(idx).0)
        })
        .collect()
}

/// Project a relation's columns onto a fixed native column order (`Edges`, `Places`, `TokenLinks`).
fn project_named_columns(native: &[NameText<'_>], target: &Shape) -> Vec<ColumnNumber> {
    target
        .as_ref()
        .iter()
        .enumerate()
        .map(|(fallback, col)| {
            let idx = native
                .iter()
                .position(|&name| <&str>::from(name) == col.name.as_ref())
                .unwrap_or(fallback);
            ColumnNumber::from(TableOrdinal::from_index(idx).0)
        })
        .collect()
}

/// Borrow an [`OwnedInput`] as a [`PlanInput`].
impl<'a> From<&'a OwnedInput> for PlanInput<'a> {
    fn from(owned: &'a OwnedInput) -> Self {
        match owned {
            OwnedInput::Frontier { rule, input } => PlanInput::Frontier(FrontierPlace {
                rule: *rule,
                input: *input,
            }),
            OwnedInput::Hosted(host) => PlanInput::Hosted(*host),
            OwnedInput::Supplied(idx) => PlanInput::Supplied(*idx),
            OwnedInput::Node(id) => PlanInput::Node(*id),
            OwnedInput::Observation { rule, input } => {
                PlanInput::Observation(BoundObservationPlace {
                    rule: *rule,
                    input: *input,
                })
            }
            OwnedInput::Relation(rel) => PlanInput::Relation(*rel),
            OwnedInput::Catalog {
                input,
                relation,
                slot,
            } => PlanInput::Catalog {
                input: *input,
                relation: *relation,
                slot: *slot,
            },
            OwnedInput::Tree {
                relation,
                catalog,
                slot,
                form,
                columns,
            } => PlanInput::Tree(TreeInput {
                relation: *relation,
                catalog: *catalog,
                slot: *slot,
                form: *form,
                columns: columns.as_slice(),
            }),
        }
    }
}
/// Borrow the underlying [`OperatorCall`] from a [`NodeCall`].
impl AsRef<OperatorCall> for NodeCall<'_> {
    fn as_ref(&self) -> &OperatorCall {
        let call = self;
        match call {
            NodeCall::Borrowed(borrowed) => borrowed,
            NodeCall::Owned(owned) => owned,
        }
    }
}
/// Resolve native relation keys and inputs using the injected catalog.
#[derive(Debug)]
pub(super) struct ProjectionBasesService<C, I> {
    /// `CatalogServicePort` describing the physical representation of relations.
    catalog: C,
    /// Shared with the lowering service.
    instruments: I,
}

impl<C: CatalogServicePort, I: Instruments> ProjectionBasesService<C, I> {
    /// Bind the catalog and its measuring adapter once.
    pub(super) const fn new(catalog: C, instruments: I) -> Self {
        Self {
            catalog,
            instruments,
        }
    }

    /// Look up catalog base metadata for one built-in relation.
    fn catalog_base_info(&self, relation: Relation) -> CatalogBaseInfo {
        let reading = self.catalog.tree_reading(relation);
        let node_columns = if reading == TreeReading::Nodes {
            self.catalog
                .columns(relation)
                .iter()
                .map(|&col| self.catalog.column_name(col))
                .collect()
        } else {
            Vec::new()
        };
        CatalogBaseInfo {
            slot: self.catalog.number_of(relation),
            reading,
            node_columns,
        }
    }
}

impl<C: CatalogServicePort, I: Instruments> ProjectionBasesServicePort
    for ProjectionBasesService<C, I>
{
    /// Look up native unique key column names for each relation in `relations`.
    fn collect_unique_keys(&self, relations: &[PlanRelation]) -> MergeKeys {
        let point = concat!(module_path!(), stringify!(::collect_unique_keys)).into();
        MergeKeys(self.instruments.measure(point, || {
            relations
                .iter()
                .map(|relation| match relation.source {
                    RelationSource::Catalog(rel) => match self.catalog.tree_reading(rel) {
                        TreeReading::Nodes => self.catalog.columns(rel).first().map(|&col| {
                            let col_name: &'static str = self.catalog.column_name(col).into();
                            NameText::from(col_name)
                        }),
                        TreeReading::Edges => EDGES_COLUMNS.get(1_usize).copied(),
                        TreeReading::Places => PLACES_COLUMNS.first().copied(),
                        TreeReading::TokenLinks | TreeReading::Filled => None,
                    },
                    RelationSource::Declared
                    | RelationSource::Hosted(_)
                    | RelationSource::Observation(_) => None,
                })
                .collect()
        }))
    }
    /// Resolve one `Base(rel_input)` for `worker_rule` into its [`ResolvedWorkerBase`].
    fn resolve_worker_base(
        &self,
        plan: &Plan,
        worker_rule: &WorkerRule,
        rel_input: RelationInput,
    ) -> ResolvedWorkerBase {
        match resolve_non_catalog_base(plan, worker_rule, rel_input) {
            WorkerBaseLookup::Resolved(resolved) => resolved,
            WorkerBaseLookup::Catalog { relation, shape } => {
                let info = self.catalog_base_info(relation);
                let owned = catalog_owned_input(rel_input, relation, &shape, &info);
                ResolvedWorkerBase { owned, shape }
            }
        }
    }
}
