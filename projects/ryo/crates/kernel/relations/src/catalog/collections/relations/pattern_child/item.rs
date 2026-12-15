//! One edge of a parsed regular-expression pattern.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::PatternChild;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = PatternChild;
}

/// The declaration of `pattern-child`.
#[macro_export]
#[doc(hidden)]
macro_rules! pattern_child {
    (@marker) => {
        /// `pattern-child`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct PatternChild;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item PatternChild,
            row { /// One edge of a parsed pattern.
                PatternChildRow },
            column { /// The columns of `pattern-child`.
                PatternChildColumn },
            expected { /// One expected row of `pattern-child`.
                PatternChildExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Many(Parent)),
            size PerElement,
            keys [],
            columns {
                /// The parent pattern element.
                parent Parent: NodeId => Node;
                /// The child pattern element.
                child Child: NodeId => Node;
                /// The child's place under the parent, from zero.
                ordinal Ordinal: Integer => Number;
                /// The child's role under the parent, in the pattern grammar's own words.
                field Field: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
            }
        }
    };
}
