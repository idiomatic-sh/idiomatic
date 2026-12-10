//! Explicit compiler-language modes computed by a language provider.
use crate::cells::types::{FileId, Flag};
use crate::terms::types::Symbol;
/// The optional `compiler-feature` relation.
#[derive(Clone, Copy, Debug)]
pub struct CompilerFeature;
/// Declare the shared feature row without interpreting language-specific feature names.
#[macro_export]
#[doc(hidden)]
macro_rules! compiler_feature {
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item CompilerFeature,
            row { /// One explicitly known feature value for a source file.
                CompilerFeatureRow },
            column { /// Compiler feature column names.
                CompilerFeatureColumn },
            expected { /// An independently expected compiler feature row.
                CompilerFeatureExpectedRow },
            class Code,
            scope File,
            notes Unneeded,
            form Filled(Whole),
            size PerElement,
            keys [],
            columns {
                /// The source file whose compiler mode was computed.
                file File: FileId => File;
                /// A language-owned, namespaced compiler feature identifier.
                feature Feature: Symbol => Symbol;
                /// Explicit known enabled or disabled state; missing capability is unknown.
                enabled Enabled: Flag => Flag;
            }
        }
    };
}
compiler_feature!(row_types);
