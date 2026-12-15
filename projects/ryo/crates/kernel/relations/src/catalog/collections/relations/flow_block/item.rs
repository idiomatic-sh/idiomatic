//! The basic blocks of the control flow graphs of a file's functions.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::types::FlowBlock;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = FlowBlock;
}

/// The declaration of `flow-block`.
#[macro_export]
#[doc(hidden)]
macro_rules! flow_block {
    (@marker) => {
        /// `flow-block`, one item of the `relations` collection: an optional relation, which a language promises or says it does not read.
        ///
        /// # Examples
        ///
        /// ```
        /// use ryo_relations::{
        ///     catalog::types::FlowBlock,
        ///     DescriptionService,
        ///     catalog::interface::RelationsItem,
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
        ///     catalog::types::FlowBlockColumn,
        ///     CatalogService,
        ///     catalog::interface::Catalog,
        ///     catalog::types::Column,
        /// };
        ///
        /// assert_eq!(CatalogService.column_name(Column::FlowBlock(FlowBlockColumn::ImplicitReturn)), "implicit-return".into());
        /// ```
        #[derive(Clone, Copy, Debug)]
        pub struct FlowBlock;
    };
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
