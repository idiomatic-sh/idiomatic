//! Diagnostics of manifest syntax and metadata schemas, independent of any lint rule.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::ManifestDiagnostic;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = ManifestDiagnostic;
}

/// Typed manifest diagnostic declaration.
#[macro_export]
#[doc(hidden)]
macro_rules! manifest_diagnostic {
    (@marker) => {
        /// One manifest diagnostic schema.
        #[derive(Clone, Copy, Debug)]
        pub struct ManifestDiagnostic;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item ManifestDiagnostic,
            row { /// One metadata diagnostic.
                ManifestDiagnosticRow },
            column { /// Metadata diagnostic columns.
                ManifestDiagnosticColumn },
            expected { /// One independently expected diagnostic row.
                ManifestDiagnosticExpectedRow },
            class Manifest,
            scope Project,
            notes Unneeded,
            form Filled(Whole),
            size PerElement,
            keys [],
            columns {
                /// The real manifest identity.
                file File: FileId => File;
                /// A reported byte span, or the genuine file origin when no finer location exists.
                span Span: ByteSpan => Span;
                /// Whether the location is a reported source span or the file origin.
                location_kind LocationKind: Symbol => Symbol;
                /// The diagnostic stage: parsing or metadata validation.
                phase Phase: Symbol => Symbol;
                /// The provider's metadata schema identity.
                schema Metadata: Symbol => Symbol;
                /// A stable provider-owned diagnostic category.
                code Code: Symbol => Symbol;
                /// The original diagnostic detail.
                message Message: Symbol => Symbol;
            }
        }
    };
}
