//! Resolve program layouts and file ordinals before framing.
use crate::cross_file::concepts::joined::schema::CheckedFileId;
use crate::cross_file::concepts::joined::types::ShardPaths;
use crate::scan::errors::FileRefusal;
use crate::scan::errors::ProjectRefusal;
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

/// The selected rule's executable plan and output layout.
pub(super) struct RulePlan<'a> {
    pub(super) plan: &'a PreparedProgram,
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
        let node = PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(u32::MAX));
        let shape = PreparedNode::from((plan, node)).shape;
        let cols = Shape::as_ref(shape);
        let mut keys = Vec::with_capacity(emit.key.len());
        for key_name in &emit.key {
            if let Some(pos) = cols.iter().position(|col| col.name == *key_name) {
                keys.push(ColumnNumber::from(u32::try_from(pos).unwrap_or(u32::MAX)));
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
