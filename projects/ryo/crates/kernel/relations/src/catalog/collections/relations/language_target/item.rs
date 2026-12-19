//! The source-language parser target associated with a file.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::LanguageTarget;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = LanguageTarget;
}

#[macro_export]
#[doc(hidden)]
macro_rules! language_target {
    (@marker) => {
        /// `language-target`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct LanguageTarget;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item LanguageTarget,
            row { /// One parser target configured for a source file.
                LanguageTargetRow },
            column { /// The columns of `language-target`.
                LanguageTargetColumn },
            expected { /// One `language-target` fixture row.
                LanguageTargetExpectedRow },
            class Engine,
            scope File,
            notes Unneeded,
            form Filled(Whole),
            size PerFile,
            keys [],
            columns {
                /// The source file whose parser configuration is described.
                file File: FileId => File;
                /// The major component of the configured parser target.
                major Major: Integer => Number;
                /// The minor component of the configured parser target.
                minor Minor: Integer => Number;
            }
        }
    };
}
