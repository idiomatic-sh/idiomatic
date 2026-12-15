//! The edges between the basic blocks of the control flow graphs of a file's functions.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::FlowEdge;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = FlowEdge;
}

/// The declaration of `flow-edge`.
#[macro_export]
#[doc(hidden)]
macro_rules! flow_edge {
    (@marker) => {
        /// `flow-edge`, one item of the `relations` collection: an optional relation, which a language promises or says it does not read.
        ///
        /// # Examples
        ///
        /// ```
        /// use ryo_relations::{
        ///     cells::interface::RelationsItem,
        ///     catalog::schema::FlowEdge,
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::{OptionalCapability, RelationPromise},
        ///     description::interface::DescriptionServicePort,
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// let description = catalog.description();
        /// assert_eq!(description.promise_of(FlowEdge::RELATION), RelationPromise::Optional(OptionalCapability::FlowEdge));
        /// ```
        ///
        /// ```
        /// use ryo_relations::{
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::{Relation, RelationLookup},
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// assert_eq!(catalog.relation_named("flow-edge".into()), RelationLookup::Found(Relation::FlowEdge));
        /// ```
        ///
        /// ```
        /// use ryo_relations::{
        ///     cells::interface::RelationsItem,
        ///     catalog::schema::FlowEdgeColumn,
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::Column,
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// assert_eq!(catalog.column_name(Column::FlowEdge(FlowEdgeColumn::EdgeKind)), "edge-kind".into());
        /// ```
        #[derive(Clone, Copy, Debug)]
        pub struct FlowEdge;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FlowEdge,
            row { /// One row of `flow-edge`.
                FlowEdgeRow },
            column { /// The columns of `flow-edge`.
                FlowEdgeColumn },
            expected { /// One expected row of `flow-edge`.
                FlowEdgeExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Whole),
            size PerElement,
            keys [],
            columns {
                /// The block the edge leaves, by its number in the file.
                source Source: Integer => Number;
                /// The block the edge enters, by its number in the file.
                target Target: Integer => Number;
                /// How control passes: normal, jump, backedge, join, finalize, new-function, unreachable, error-explicit or error-implicit.
                edge_kind EdgeKind: Symbol => Symbol;
                /// The edge's place among the edges leaving its source, in the order the language's flow analysis follows them, from 0.
                ordinal Ordinal: Integer => Number;
                /// The file it is in.
                file File: FileId => File;
            }
        }
    };
}
