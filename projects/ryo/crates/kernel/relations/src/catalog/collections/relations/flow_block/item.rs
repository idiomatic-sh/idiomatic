//! The basic blocks of the control flow graphs of a file's functions.
use crate::cells::types::{FileId, Flag, Integer};

/// `flow-block`, one item of the `relations` collection: an optional relation, which a language promises or says it does not read.
///
/// # Examples
///
/// ```
/// use ryo_relations::{
///     flow_block::FlowBlock,
///     DescriptionService,
///     RelationsItem,
///     catalog::types::{OptionalCapability, RelationPromise},
///     description::interface::Description,
/// };
///
/// assert_eq!(DescriptionService.promise_of(FlowBlock::relation()), RelationPromise::Optional(OptionalCapability::FlowBlock));
/// ```
///
/// ```
/// use ryo_relations::{
///     CatalogService,
///     catalog::interface::Catalog,
///     catalog::types::{Relation, RelationLookup},
/// };
///
/// assert_eq!(CatalogService.relation_named("flow-block".into()), RelationLookup::Found(Relation::FlowBlock));
/// ```
///
/// ```
/// use ryo_relations::{
///     flow_block::FlowBlockColumn,
///     CatalogService,
///     catalog::interface::Catalog,
///     catalog::types::Column,
/// };
///
/// assert_eq!(CatalogService.column_name(Column::FlowBlock(FlowBlockColumn::ImplicitReturn)), "implicit-return".into());
/// ```
#[derive(Clone, Copy, Debug)]
pub struct FlowBlock;

/// The declaration of `flow-block`.
#[macro_export]
#[doc(hidden)]
macro_rules! flow_block {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FlowBlock,
            row { /// One row of `flow-block`.
                FlowBlockRow },
            column { /// The columns of `flow-block`.
                FlowBlockColumn },
            expected { /// One expected row of `flow-block`.
                FlowBlockExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Whole),
            size PerElement,
            keys [],
            columns {
                /// The block, by its number in the file.
                block Block: Integer => Number;
                /// Whether the graph's builder marks the block reachable: lowered after a return, throw, break or continue.
                reachable Reachable: Flag => Flag;
                /// Whether control can reach the block once a loop whose condition is the literal `true` exits only through a break.
                live Live: Flag => Flag;
                /// Whether the block ends its function by falling off its end.
                implicit_return ImplicitReturn: Flag => Flag;
                /// The file it is in.
                file File: FileId => File;
            }
        }
    };
}
flow_block!(row_types);
