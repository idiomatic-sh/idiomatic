//! Base resolution, native column projection, and logical program assembly helpers.

use crate::lower::concepts::bases::types::{
    LogicalEmitRecord, LogicalSubjectRecord, MergedNode, OwnedDeclaration, OwnedInput,
    ResolvedWorkerBase,
};
use crate::lower::constants::{EDGES_COLUMNS, PLACES_COLUMNS, TOKEN_LINKS_COLUMNS};
use crate::lower::types::{Plan, RelationSource, WorkerRule};
use ryo_operators::{
    BoundObservationPlace, FrontierPlace, InputNumber, LogicalNode, LogicalProgram, PlanInput,
    PlanInputList, RelationInput, TreeForm, TreeInput,
};
use ryo_relations::{Catalog, Relation, TreeReading};
use ryo_table::{ColumnNumber, NameText, Shape};

/// Resolve one `Base(rel_input)` for `worker_rule` into its [`ResolvedWorkerBase`].
pub(crate) fn resolve_worker_base<C>(
    catalog: &C,
    plan: &Plan,
    worker_rule: &WorkerRule,
    rel_input: RelationInput,
) -> ResolvedWorkerBase
where
    C: Catalog,
{
    let rel_idx = usize::try_from(u32::from(rel_input)).unwrap_or(0);
    let Some(relation) = plan.relations.get(rel_idx) else {
        return ResolvedWorkerBase {
            owned: OwnedInput::Relation(rel_input),
            shape: Shape::from(Vec::new()),
        };
    };
    if let Some(given) = worker_rule
        .given
        .iter()
        .find(|base| base.relation == rel_input)
    {
        let alias_idx = usize::try_from(u32::from(given.alias)).unwrap_or(0);
        return ResolvedWorkerBase {
            owned: OwnedInput::Supplied(InputNumber::from(alias_idx)),
            shape: relation.shape.clone(),
        };
    }
    let owned = match relation.source {
        RelationSource::Catalog(rel) => {
            let slot = catalog.number_of(rel);
            match catalog.tree_reading(rel) {
                TreeReading::Nodes => OwnedInput::Tree {
                    relation: rel_input,
                    catalog: rel,
                    slot,
                    form: TreeForm::Elements,
                    columns: project_catalog_columns(catalog, rel, &relation.shape),
                },
                TreeReading::Edges => OwnedInput::Tree {
                    relation: rel_input,
                    catalog: rel,
                    slot,
                    form: TreeForm::Edges,
                    columns: project_named_columns(EDGES_COLUMNS, &relation.shape),
                },
                TreeReading::Places => OwnedInput::Tree {
                    relation: rel_input,
                    catalog: rel,
                    slot,
                    form: TreeForm::Places,
                    columns: project_named_columns(PLACES_COLUMNS, &relation.shape),
                },
                TreeReading::TokenLinks => OwnedInput::Tree {
                    relation: rel_input,
                    catalog: rel,
                    slot,
                    form: TreeForm::TokenLinks,
                    columns: project_named_columns(TOKEN_LINKS_COLUMNS, &relation.shape),
                },
                TreeReading::Filled => OwnedInput::Catalog {
                    input: rel_input,
                    relation: rel,
                    slot,
                },
            }
        }
        RelationSource::Declared => OwnedInput::Relation(rel_input),
        RelationSource::Hosted(host) => OwnedInput::Hosted(host),
        RelationSource::Observation(obs_id) => OwnedInput::Observation {
            rule: worker_rule.rule,
            input: obs_id,
        },
    };
    ResolvedWorkerBase {
        owned,
        shape: relation.shape.clone(),
    }
}

/// Project a relation's columns onto its native catalog column ordinals.
fn project_catalog_columns<C>(catalog: &C, relation: Relation, target: &Shape) -> Vec<ColumnNumber>
where
    C: Catalog,
{
    let native = catalog.columns(relation);
    ryo_table::table::service::columns(target)
        .iter()
        .enumerate()
        .map(|(fallback, col)| {
            let idx = native
                .iter()
                .position(|&native_col| {
                    <&str>::from(catalog.column_name(native_col)) == col.name.as_ref()
                })
                .unwrap_or(fallback);
            ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX))
        })
        .collect()
}

/// Project a relation's columns onto a fixed native column order (`Edges`, `Places`, `TokenLinks`).
fn project_named_columns(native: &[NameText<'_>], target: &Shape) -> Vec<ColumnNumber> {
    ryo_table::table::service::columns(target)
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

/// Materialize a borrowed [`LogicalProgram`] from prepared logical slices.
pub(crate) fn assemble_logical_program<'p>(
    declarations: &'p [OwnedDeclaration],
    nodes: &[MergedNode<'p>],
    borrowed_lists: &'p [Vec<PlanInput<'p>>],
    subjects: &[LogicalSubjectRecord],
    emits: &[LogicalEmitRecord],
) -> LogicalProgram<'p> {
    let mut program = ryo_operators::prepare::service::logical_program();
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
                call: merged.call,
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
