//! Resolve program layouts and file ordinals before framing.
use super::types::{ShardScratch, ShardTableCache};
use crate::cross_file::concepts::joined::schema::CheckedFileId;
use crate::cross_file::concepts::joined::types::ShardPaths;
use crate::cross_file::constants::MAX_SHARD_CACHED_TABLES;
use crate::scan::errors::FileRefusal;
use crate::scan::errors::ProjectRefusal;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::load::types::ProgramEmitView;
use ryo_programs::load::types::ProgramPlanView;
use ryo_programs::load::types::Programs;
use ryo_relations::cells::types::FileId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, Count};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::sync::Arc;

/// The selected rule's executable plan and output layout.
pub(super) struct RulePlan<'a> {
    /// Prepared operator graph.
    pub(super) plan: &'a PreparedProgram,
    /// Bound answer layout.
    pub(super) emit: BoundEmit,
}
impl<'a> TryFrom<(&'a Programs, RuleOrdinal)> for RulePlan<'a> {
    type Error = FileRefusal;
    fn try_from((programs, rule): (&'a Programs, RuleOrdinal)) -> Result<Self, Self::Error> {
        let plan = ProgramPlanView::from((programs, rule))
            .0
            .map_err(|error| FileRefusal::Project(ProjectRefusal::from(error.to_string())))?;
        let emit = ProgramEmitView::from((programs, rule))
            .0
            .map_err(|error| FileRefusal::Project(ProjectRefusal::from(error.to_string())))?;
        let node = PlanNodeId::from(
            u32::try_from(usize::from(emit.step)).map_err(|_overflow| FileRefusal::OverBudget)?,
        );
        let shape = PreparedNode::from((plan, node)).shape;
        let cols = Shape::as_ref(shape);
        let mut keys = Vec::with_capacity(emit.key.len());
        for key_name in &emit.key {
            if let Some(pos) = cols.iter().position(|col| col.name == *key_name) {
                keys.push(ColumnNumber::from(
                    u32::try_from(pos).map_err(|_overflow| FileRefusal::OverBudget)?,
                ));
            }
        }
        Ok(Self {
            plan,
            emit: BoundEmit {
                node,
                subject: emit.subject_column,
                key: keys.into_boxed_slice(),
            },
        })
    }
}

/// File numbers for the entire inventory.
pub(super) struct NumberedInventory(pub(super) Vec<FileId>);
impl TryFrom<(&[FilePath], &mut ShardPaths<'_>)> for NumberedInventory {
    type Error = FileRefusal;
    fn try_from(
        (inventory, shard_paths): (&[FilePath], &mut ShardPaths<'_>),
    ) -> Result<Self, Self::Error> {
        let mut numbers = Vec::with_capacity(inventory.len());
        for inv in inventory {
            numbers.push(CheckedFileId::try_from((&mut *shard_paths, inv))?.0);
        }
        Ok(Self(numbers))
    }
}

/// Translate a host-local file number while leaving other cells untouched.
pub(super) struct RenumberedHostCell(pub(super) CellWord);
impl From<(CellKind, CellWord, &[FileId])> for RenumberedHostCell {
    fn from((kind, word, numbers): (CellKind, CellWord, &[FileId])) -> Self {
        if kind == CellKind::File {
            let index = usize::try_from(u64::from(word)).unwrap_or(usize::MAX);
            Self(
                numbers
                    .get(index)
                    .map_or(word, |&id| CellWord::from(u64::from(u32::from(id)))),
            )
        } else {
            Self(word)
        }
    }
}
/// Shared ordinals for one ordered inventory within the shard.
pub(super) struct InventoryNumbers(pub(super) Arc<[FileId]>);
impl
    TryFrom<(
        &[FilePath],
        &mut ShardPaths<'_>,
        Count,
        &mut FxHashMap<Count, Arc<[FileId]>>,
    )> for InventoryNumbers
{
    type Error = FileRefusal;
    fn try_from(
        (inventory, paths, scope, retained): (
            &[FilePath],
            &mut ShardPaths<'_>,
            Count,
            &mut FxHashMap<Count, Arc<[FileId]>>,
        ),
    ) -> Result<Self, Self::Error> {
        if let Some(cached) = retained.get(&scope) {
            return Ok(Self(Arc::clone(cached)));
        }
        let numbers = Arc::<[FileId]>::from(NumberedInventory::try_from((inventory, paths))?.0);
        if retained.len() < MAX_SHARD_CACHED_TABLES {
            let _previous = retained.insert(scope, Arc::clone(&numbers));
        }
        Ok(Self(numbers))
    }
}

impl<S: Tables> Default for ShardTableCache<S> {
    fn default() -> Self {
        Self {
            host_tables: BTreeMap::new(),
            project_tables: BTreeMap::new(),
            inventory_numbers: FxHashMap::default(),
            cached_cells: Count::from(0_usize),
        }
    }
}

impl<S: Tables, L, I, W> Debug for ShardScratch<'_, S, L, I, W> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ShardScratch))
            .field(stringify!(host_tables), &self.table_cache.host_tables.len())
            .finish_non_exhaustive()
    }
}
