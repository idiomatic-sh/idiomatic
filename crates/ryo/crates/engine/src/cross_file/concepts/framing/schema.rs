//! Host table binding, inventory numbering, and request fact binding helpers.

use crate::cross_file::concepts::joined::service::{
    InventoryPresence, build_inventory_table, materialize_project_table,
};
use crate::cross_file::concepts::joined::types::checked_file_id;
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::concepts::readiness::schema::filesystem_file_name;
use crate::cross_file::concepts::repeats::types::ProjectMemoTable;
use crate::cross_file::constants::CROSS_FILE_EVALUATE_BIND_HOSTED;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::errors::FileRefusal;
use crate::scan::types::ScanBinding;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_operators::{FileBuffers, HostedNumber, PlanNodeId, RelationInput, RuleOrdinal};
use ryo_programs::{BoundEmit, Programs};
use ryo_relations::{Catalog, FileId, NameRef, Relation, RelationLookup, RowScope};
use ryo_symbols::Dictionary;
use ryo_table::{ColumnNumber, Count, Tables};
use std::collections::BTreeSet;

/// Bound fact tables plus project tables captured in `RelationInput` order for repeat memo checks.
pub(crate) struct BoundRequestFacts<T> {
    /// Bound fact tables keyed by `RelationInput`.
    pub facts: FxHashMap<RelationInput, T>,
    /// Project base tables in `RelationInput` order for repeat memo comparison.
    pub project_for_memo: Vec<ProjectMemoTable<T>>,
}

/// Collects project-scope catalog relations read by `rule` in `programs`.
pub(crate) fn project_relations_for_rule<Cat>(
    catalog: &Cat,
    programs: &Programs,
    rule: RuleOrdinal,
) -> Vec<Relation>
where
    Cat: Catalog,
{
    let mut rels = Vec::new();
    for base in ryo_programs::bases(programs, rule) {
        if let RelationLookup::Found(rel) =
            catalog.relation_named(NameRef::from(base.name.as_ref()))
            && catalog.scope_of(rel) == RowScope::Project
            && !rels.contains(&rel)
        {
            rels.push(rel);
        }
    }
    rels
}

/// Fills every host table referenced by `binding.hosted` from `hosted_suppliers` into `buffers`.
///
/// # Errors
///
/// Preserves any original host [`FileRefusal`] or table validation error.
pub(crate) fn bind_request_hosts<S, H, I>(
    binding: &ScanBinding,
    hosted_suppliers: &[H],
    buffers: &mut FileBuffers<S>,
    words: &mut Dictionary,
    instruments: &I,
) -> Result<FxHashMap<HostedNumber, S::Table>, FileRefusal>
where
    S: Tables,
    H: HostTables,
    I: Instruments,
{
    let start = instruments.enter(CROSS_FILE_EVALUATE_BIND_HOSTED);
    let mut bound = FxHashMap::default();
    for &source in &binding.hosted {
        if bound.contains_key(&source.table) {
            continue;
        }
        let supplier_idx = usize::from(source.supplier);
        let table_idx = usize::try_from(u32::from(source.table)).unwrap_or(usize::MAX);
        let Some(host) = hosted_suppliers.get(supplier_idx) else {
            instruments.leave(start, &[]);
            return Err(FileRefusal::Operator(
                ryo_operators::OperatorFault::MissingInput,
            ));
        };
        let Some(shape) = host.shapes().get(table_idx) else {
            instruments.leave(start, &[]);
            return Err(FileRefusal::Operator(
                ryo_operators::OperatorFault::MissingInput,
            ));
        };
        let prepared = ryo_operators::run::service::prepare(buffers, shape);
        let mut filler = ryo_operators::run::service::write_filled(buffers, &prepared);
        if let Err(err) = host.fill(source.table, words, &mut filler) {
            instruments.leave(start, &[]);
            return Err(err);
        }
        let validated = match ryo_operators::run::service::filled(buffers, filler) {
            Ok(filled_table) => filled_table,
            Err(err) => {
                instruments.leave(start, &[]);
                return Err(FileRefusal::Table(err));
            }
        };
        let table = ryo_operators::run::service::bound(buffers, &validated);
        let _prev = bound.insert(source.table, table);
    }
    instruments.leave(start, &[]);
    Ok(bound)
}

/// Resolves a rule's `PlanEmit` into a [`BoundEmit`] over its own prepared plan.
#[must_use = "Pass BoundEmit to locate_emit_candidates and AnswerTable::publish."]
pub(crate) fn bound_emit_for_rule(programs: &Programs, rule: RuleOrdinal) -> BoundEmit {
    let plan = ryo_programs::program_plan(programs, rule);
    let emit = ryo_programs::program_emit(programs, rule);
    let node = PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(u32::MAX));
    let shape = ryo_operators::prepare::service::shape(plan, node);
    let cols = ryo_table::table::service::columns(shape);
    let mut keys = Vec::with_capacity(emit.key.len());
    for key_name in &emit.key {
        if let Some(pos) = cols.iter().position(|col| col.name == *key_name) {
            keys.push(ColumnNumber::from(u32::try_from(pos).unwrap_or(u32::MAX)));
        }
    }
    BoundEmit {
        node,
        subject: emit.subject_column,
        key: keys.into_boxed_slice(),
    }
}

/// Numbers a request's inventory in the shard's path vector, reusing existing ordinals.
///
/// # Errors
///
/// Returns [`FileRefusal::Table`] with `TooManyRows` if the path count exceeds `u32::MAX`.
pub(crate) fn number_inventory(
    inventory: &[FilePath],
    paths: &mut Vec<FilePath>,
    path_ids: &mut FxHashMap<FilePath, FileId>,
) -> Result<Vec<FileId>, FileRefusal> {
    let mut numbers = Vec::with_capacity(inventory.len());
    for inv in inventory {
        let id = if let Some(&existing) = path_ids.get(inv) {
            existing
        } else {
            let next = checked_file_id(Count::from(paths.len())).map_err(FileRefusal::Table)?;
            paths.push(inv.clone());
            let _prev = path_ids.insert(inv.clone(), next);
            next
        };
        numbers.push(id);
    }
    Ok(numbers)
}

/// Pre-binds `filesystem.file` and project relations for a cross-file rule evaluation.
///
/// # Errors
///
/// Returns [`FileRefusal`] if inventory synthesis fails.
#[expect(
    clippy::too_many_arguments,
    reason = "Fact binding maps rule bases to inventory and collected project populations in the active shard."
)]
pub(crate) fn bind_request_facts<S, Cat>(
    catalog: &Cat,
    programs: &Programs,
    rule: RuleOrdinal,
    admitted_files: &[FileId],
    missing_ids: &BTreeSet<FileId>,
    inventory_state: InventoryPresence,
    population: Option<&CollectedPopulation<S::Packed>>,
    paths: &mut Vec<FilePath>,
    path_ids: &mut FxHashMap<FilePath, FileId>,
    words: &mut Dictionary,
    buffers: &mut FileBuffers<S>,
) -> Result<BoundRequestFacts<S::Table>, FileRefusal>
where
    S: Tables,
    Cat: Catalog,
{
    let mut facts: FxHashMap<RelationInput, S::Table> = FxHashMap::default();
    let mut project_for_memo: Vec<ProjectMemoTable<S::Table>> = Vec::new();
    let bases = ryo_programs::bases(programs, rule);
    for (base_idx, base) in bases.iter().enumerate() {
        let rel_input = RelationInput::from(u32::try_from(base_idx).unwrap_or(u32::MAX));
        if base.name.as_ref() == <&str>::from(filesystem_file_name()) {
            let inv_table =
                build_inventory_table(admitted_files, missing_ids, inventory_state, buffers)?;
            let _prev = facts.insert(rel_input, inv_table);
            continue;
        }
        if let RelationLookup::Found(rel) =
            catalog.relation_named(NameRef::from(base.name.as_ref()))
            && catalog.scope_of(rel) == RowScope::Project
            && let Some(pop) = population
            && let Some(packed) = pop.tables.get(&rel)
        {
            let mut intern_fn = |path: &FilePath| -> Result<FileId, FileRefusal> {
                if let Some(&id) = path_ids.get(path) {
                    Ok(id)
                } else {
                    let next =
                        checked_file_id(Count::from(paths.len())).map_err(FileRefusal::Table)?;
                    paths.push(path.clone());
                    let _prev = path_ids.insert(path.clone(), next);
                    Ok(next)
                }
            };
            let mat = materialize_project_table(
                catalog,
                rel,
                pop,
                packed,
                &mut intern_fn,
                words,
                buffers,
            )?;
            project_for_memo.push(ProjectMemoTable {
                input: rel_input,
                table: mat.clone(),
            });
            let _prev = facts.insert(rel_input, mat);
        }
    }
    Ok(BoundRequestFacts {
        facts,
        project_for_memo,
    })
}
