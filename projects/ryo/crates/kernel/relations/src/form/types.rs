//! Streaming inputs and outputs of the typed relation projector.
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::Relation;
use crate::row_writer::types::{Missing, PartialReport, ReportScope, ReportText};

/// Preserve each relation's exact input and output widths, including mixed batches.
macro_rules! events {
    ( $( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        /// One relation row or partial report in emission order.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum TypedEntry<'a> {
            $( $(
                #[doc = stringify!($row)]
                $item(crate::catalog::types::$row),
            )* )*
            /// A partial report whose text remains borrowed from the source.
            Partial {
                /// Incomplete relation.
                relation: Relation,
                /// Project or file affected.
                scope: ReportScope,
                /// Original report text.
                report: ReportText<'a>,
                /// Affected rows.
                missing: Missing,
            }
        }
        /// One fixed-width row or report delivered by the projection.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum EncodedEntry<'a> {
            $( $(
                #[doc = stringify!($row)]
                $item(<crate::catalog::types::$item as RelationsItem>::Words),
            )* )*
            /// A partial report for the given relation.
            Partial(Relation, PartialReport<'a>),
        }
    };
}
each_relation!(events);

/// A complete drain of buffered rows and partial reports.
#[derive(strum::IntoStaticStr)]
pub(super) enum ProjectionPoint {
    /// Project a typed batch to ordered words and partials.
    #[strum(serialize = "relations.form.project")]
    Batch,
}
