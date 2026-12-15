//! The steps of the basic blocks of a file's functions, in order: the statements, exits and tests that pass control.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::FlowStep;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = FlowStep;
}

/// The declaration of `flow-step`.
#[macro_export]
#[doc(hidden)]
macro_rules! flow_step {
    (@marker) => {
        /// `flow-step`, one item of the `relations` collection: an optional relation, which a language promises or says it does not read.
        ///
        /// # Examples
        ///
        /// ```
        /// use ryo_relations::{
        ///     cells::interface::RelationsItem,
        ///     catalog::schema::FlowStep,
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::{OptionalCapability, RelationPromise},
        ///     description::interface::DescriptionServicePort,
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// let description = catalog.description();
        /// assert_eq!(description.promise_of(FlowStep::RELATION), RelationPromise::Optional(OptionalCapability::FlowStep));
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
        /// assert_eq!(catalog.relation_named("flow-step".into()), RelationLookup::Found(Relation::FlowStep));
        /// ```
        ///
        /// ```
        /// use ryo_relations::{
        ///     cells::interface::RelationsItem,
        ///     catalog::schema::FlowStepColumn,
        ///     catalog::interface::CatalogServicePort,
        ///     catalog::types::Column,
        /// };
        ///
        /// # mod composition { include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/composition/builder.rs")); }
        /// let catalog = composition::catalog(instrumentation::Off);
        /// assert_eq!(catalog.column_name(Column::FlowStep(FlowStepColumn::StepKind)), "step-kind".into());
        /// ```
        #[derive(Clone, Copy, Debug)]
        pub struct FlowStep;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item FlowStep,
            row { /// One row of `flow-step`.
                FlowStepRow },
            column { /// The columns of `flow-step`.
                FlowStepColumn },
            expected { /// One expected row of `flow-step`.
                FlowStepExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Whole),
            size PerElement,
            keys [],
            columns {
                /// The block the step is in, by its number in the file.
                block Block: Integer => Number;
                /// The step's place in its block, from zero, steps with no element counted.
                ordinal Ordinal: Integer => Number;
                /// What the step does: statement, return, return-undefined, break, break-labeled, continue, continue-labeled, throw, condition, iteration-of or iteration-in.
                step_kind StepKind: Symbol => Symbol;
                /// The element the step is.
                node Node: NodeId => Node;
                /// The file it is in.
                file File: FileId => File;
            }
        }
    };
}
