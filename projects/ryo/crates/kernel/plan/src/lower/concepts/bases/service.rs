//! Base resolution, native column projection, and logical program assembly helpers.

use crate::lower::concepts::bases::types::{
    CatalogBaseInfo, LogicalEmitRecord, LogicalSubjectRecord, MergedNode, NodeCall,
    OwnedDeclaration, OwnedInput, ResolvedWorkerBase, WorkerBaseLookup,
};
use crate::lower::constants::{EDGES_COLUMNS, PLACES_COLUMNS, TOKEN_LINKS_COLUMNS};
use crate::lower::types::{Plan, RelationSource, WorkerRule};
use instrumentation::Instruments;
use ryo_operators::prepare::types::LogicalCapacity;
use ryo_operators::{
    BoundObservationPlace, FrontierPlace, InputNumber, LogicalNode, LogicalProgram, OperatorCall,
    PlanInput, PlanInputList, RelationInput, TreeForm, TreeInput,
};
use ryo_relations::{
    catalog::interface::Catalog,
    catalog::types::{NameRef, Relation, TreeReading},
};
use ryo_table::table::{schema::{ColumnNumber, Shape}, types::{Count, NameText}};

/// Build the [`OwnedInput`] for a catalog relation from pre-resolved [`CatalogBaseInfo`].
pub(crate) fn catalog_owned_input(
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
pub(crate) fn resolve_non_catalog_base(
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
    ryo_table::table::schema::Shape::as_ref(target)
        .iter()
        .enumerate()
        .map(|(fallback, col)| {
            let idx = native
                .iter()
                .position(|&name| <&str>::from(name) == col.name.as_ref())
                .unwrap_or(fallback);
            ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX))
        })
        .collect()
}

/// Project a relation's columns onto a fixed native column order (`Edges`, `Places`, `TokenLinks`).
fn project_named_columns(native: &[NameText<'_>], target: &Shape) -> Vec<ColumnNumber> {
    ryo_table::table::schema::Shape::as_ref(target)
        .iter()
        .enumerate()
        .map(|(fallback, col)| {
            let idx = native
                .iter()
                .position(|&name| <&str>::from(name) == col.name.as_ref())
                .unwrap_or(fallback);
            ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX))
        })
        .collect()
}

/// Borrow an [`OwnedInput`] as a [`PlanInput`].
pub(crate) fn borrow_input(owned: &OwnedInput) -> PlanInput<'_> {
    match owned {
        OwnedInput::Frontier { rule, input } => PlanInput::Frontier(FrontierPlace {
            rule: *rule,
            input: *input,
        }),
        OwnedInput::Hosted(host) => PlanInput::Hosted(*host),
        OwnedInput::Supplied(idx) => PlanInput::Supplied(*idx),
        OwnedInput::Node(id) => PlanInput::Node(*id),
        OwnedInput::Observation { rule, input } => PlanInput::Observation(BoundObservationPlace {
            rule: *rule,
            input: *input,
        }),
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

/// Borrow the underlying [`OperatorCall`] from a [`NodeCall`].
pub(crate) fn node_call_ref<'a>(call: &'a NodeCall<'_>) -> &'a OperatorCall {
    match call {
        NodeCall::Borrowed(borrowed) => borrowed,
        NodeCall::Owned(owned) => owned,
    }
}

/// Materialize a borrowed [`LogicalProgram`] from prepared logical slices.
pub(crate) fn assemble_logical_program<'a>(
    declarations: &'a [OwnedDeclaration],
    nodes: &'a [MergedNode<'_>],
    borrowed_lists: &'a [Vec<PlanInput<'a>>],
    subjects: &[LogicalSubjectRecord],
    emits: &[LogicalEmitRecord],
) -> LogicalProgram<'a> {
    let mut program = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::reserve_logical(
        &mut program,
        LogicalCapacity {
            sources: Count::from(declarations.len()),
            nodes: Count::from(nodes.len()),
            emits: Count::from(emits.len()),
        },
    );
    for decl in declarations {
        ryo_operators::prepare::service::input(
            &mut program,
            borrow_input(&decl.input),
            decl.shape.clone(),
        );
    }
    for (merged, inputs) in nodes.iter().zip(borrowed_lists) {
        let _id = ryo_operators::prepare::service::node(
            &mut program,
            LogicalNode {
                call: node_call_ref(&merged.call),
                inputs: PlanInputList(inputs.as_slice()),
                scope: merged.scope,
            },
        );
    }
    for subject_rec in subjects {
        ryo_operators::prepare::service::subject(
            &mut program,
            subject_rec.node,
            subject_rec.subject,
        );
    }
    for emit_rec in emits {
        ryo_operators::prepare::service::emit(
            &mut program,
            emit_rec.rule,
            emit_rec.node,
            emit_rec.subject_column,
        );
    }
    program
}

/// Resolve native relation keys and inputs using the injected catalog.
#[derive(Debug)]
pub(crate) struct BaseInputs<'i, C, I> {
    /// Catalog describing the physical representation of relations.
    catalog: &'i C,
    /// Shared with the lowering service.
    instruments: &'i I,
}

impl<'i, C: Catalog, I: Instruments> BaseInputs<'i, C, I> {
    /// Bind the catalog and its measuring adapter once.
    pub(crate) const fn new(catalog: &'i C, instruments: &'i I) -> Self {
        Self {
            catalog,
            instruments,
        }
    }

    /// Look up native unique key column names for each relation in `relations`.
    pub(crate) fn collect_unique_keys(
        &self,
        relations: &[crate::lower::types::PlanRelation],
    ) -> Vec<Option<NameText<'static>>> {
        let point = concat!(module_path!(), stringify!(::collect_unique_keys)).into();
        self.instruments.measure(point, || {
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
        })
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

    /// Resolve one `Base(rel_input)` for `worker_rule` into its [`ResolvedWorkerBase`].
    pub(crate) fn resolve_worker_base(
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
