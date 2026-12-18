//! The basic block each element of a file's functions is evaluated in.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::FlowMember;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = FlowMember;
}

/// The declaration of `flow-member`.
#[macro_export]
#[doc(hidden)]
macro_rules! flow_member {
    (@marker) => {
        /// `flow-member`, one item of the `relations` collection: an optional relation, which a language promises or says it does not read.
        ///
        /// # Examples
        ///
        /// ```
        /// use ryo_relations::{
        ///     cells::interface::RelationsItem,
        ///     catalog::schema::FlowMember,
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::{OptionalCapability, RelationPromise},
        ///     description::interface::DescriptionServicePort,
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// let description = catalog.description();
        /// assert_eq!(description.promise_of(FlowMember::RELATION), RelationPromise::Optional(OptionalCapability::FlowMember));
        /// ```
        ///
        /// ```
        /// use ryo_relations::{
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::{Relation, RelationLookup},
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// assert_eq!(catalog.relation_named("flow-member".into()), RelationLookup::Found(Relation::FlowMember));
        /// ```
        ///
        /// ```
        /// use ryo_relations::{
        ///     cells::interface::RelationsItem,
        ///     catalog::schema::FlowMemberColumn,
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::Column,
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/factory.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// assert_eq!(catalog.column_name(Column::FlowMember(FlowMemberColumn::Block)), "block".into());
        /// ```
        #[derive(Clone, Copy, Debug)]
        pub struct FlowMember;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FlowMember,
            row { /// One row of `flow-member`.
                FlowMemberRow },
            column { /// The columns of `flow-member`.
                FlowMemberColumn },
            expected { /// One expected row of `flow-member`.
                FlowMemberExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Node)),
            size PerElement,
            keys [],
            columns {
                /// The element.
                node Node: NodeId => Node;
                /// The block it is evaluated in, by its number in the file.
                block Block: Integer => Number;
                /// The file it is in.
                file File: FileId => File;
            }
        }
    };
}
