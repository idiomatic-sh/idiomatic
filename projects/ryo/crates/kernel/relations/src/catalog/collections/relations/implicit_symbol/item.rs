//! Potential implicit names of a language execution environment; file identity binds the provider catalog.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::ImplicitSymbol;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = ImplicitSymbol;
}

/// Declare the reusable builtin catalog relation.
#[macro_export]
#[doc(hidden)]
macro_rules! implicit_symbol {
    (@marker) => {
        /// Potential implicit names, their origins and version availability, without fabricated declarations.
        #[derive(Clone, Copy, Debug)]
        pub struct ImplicitSymbol;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
        item ImplicitSymbol,
        row { /// One provider catalog entry, independent of the file's expressions.
        ImplicitSymbolRow },
        column { /// Canonical name and numeric availability components.
        ImplicitSymbolColumn },
        expected { /// Independently specified catalog entry.
        ImplicitSymbolExpectedRow },
        class Code,
        scope File,
        notes Unneeded,
        form Filled(Whole),
        size PerElement,
        keys [],
        columns {
        /// Canonical bare name potentially supplied by the language environment.
        name Name: Symbol => Symbol;
                /// Origin: builtin fallback, supplied module global, or platform-specific builtin.
                kind Kind: Symbol => Symbol;
                /// Actual module visibility root; not a fabricated declaration or assertion of initialization.
                scope Scope: NodeId => Node;
        /// First major language version supporting this implicit name, not the configured target.
        since_major SinceMajor: Integer => Number;
        /// First minor language version supporting this implicit name, compared numerically.
        since_minor SinceMinor: Integer => Number;
        /// Source file whose provider supplies this catalog; no synthetic syntax occurrence is implied.
        file File: FileId => File;
        }
        }
    };
}
