//! The `analyzed_source` relation: one row for each source file a language examined in full when it linked the
//! files to one another; the language's `project` use case writes it.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::AnalyzedSource;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = AnalyzedSource;
}

/// The declaration of `analyzed_source`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! analyzed_source {
    (@marker) => {
        /// `analyzed_source`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct AnalyzedSource;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item AnalyzedSource,
            row {
                /// One row of `analyzed_source`.
                AnalyzedSourceRow
            },
            column {
                /// The columns of `analyzed_source`.
                AnalyzedSourceColumn
            },
            expected {
                /// One row of `analyzed_source` as a fixture states it.
                AnalyzedSourceExpectedRow
            },
            class Manifest,
            scope Project,
            notes Needed,
            form Filled(Whole),
            size PerFile,
            keys [],
            columns {
                /// The file.
                path Path: FileId => File;
            }
        }
    };
}
