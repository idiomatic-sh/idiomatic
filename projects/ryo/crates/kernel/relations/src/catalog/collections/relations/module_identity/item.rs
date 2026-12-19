//! A source file's language-defined importable module path, established by project context.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::ModuleIdentity;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = ModuleIdentity;
}

/// Declare the module identity row and its real source-file key.
#[macro_export]
#[doc(hidden)]
macro_rules! module_identity {
    (@marker) => {
        /// Optional project-produced module identity.
        #[derive(Clone, Copy, Debug)]
        pub struct ModuleIdentity;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item ModuleIdentity,
            row { /// One known importable source module.
                ModuleIdentityRow },
            column { /// Module identity columns.
                ModuleIdentityColumn },
            expected { /// Authored module identity row.
                ModuleIdentityExpectedRow },
            class Manifest,
            scope Project,
            notes Unneeded,
            form Filled(Whole),
            size PerFile,
            keys [],
            columns {
                /// Actual requested source file.
                file File: FileId => File;
                /// Language-defined dotted module path.
                path Path: Symbol => Symbol;
                /// Raw source filename stem after removing only the language-defined source extension.
                module_name ModuleName: Symbol => Symbol;
                /// Raw containing package directory basename, preserving punctuation and case.
                package_name PackageName: Symbol => Symbol;
                /// Raw highest contiguous package directory basename, preserving punctuation and case.
                package_root_name PackageRootName: Symbol => Symbol;
            }
        }
    };
}
