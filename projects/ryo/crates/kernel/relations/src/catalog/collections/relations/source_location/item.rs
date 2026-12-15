//! The `source-location` relation: source coordinates shared by all language readers.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::SourceLocation;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = SourceLocation;
}

/// Declares the columns of source locations.
#[macro_export]
#[doc(hidden)]
macro_rules! source_location {
    (@marker) => {
        /// Source coordinates for a node or token.
        #[derive(Clone, Copy, Debug)]
        pub struct SourceLocation;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item SourceLocation,
            row { /// One source location.
                SourceLocationRow },
            column { /// The columns of a source location.
                SourceLocationColumn },
            expected { /// An expected source location.
                SourceLocationExpectedRow },
            class Structure,
            scope File,
            notes Unneeded,
            form Filled(Unique(Id)),
            size PerElement,
            keys [],
            columns {
                /// The node or token.
                id Id: NodeId => Node;
                /// Its file.
                file File: FileId => File;
                /// Its half-open byte range.
                span Span: ByteSpan => Span;
                /// The one-based line of the start endpoint.
                start_line StartLine: Integer => Number;
                /// The one-based line of the exclusive end endpoint.
                end_line EndLine: Integer => Number;
                /// The zero-based UTF-8 byte offset of the start endpoint.
                start_byte StartByte: Integer => Number;
                /// The zero-based UTF-8 byte offset of the exclusive end endpoint.
                end_byte EndByte: Integer => Number;
                /// The zero-based UTF-8 byte column of the start endpoint.
                start_column StartColumn: Integer => Number;
                /// The zero-based UTF-8 byte column of the exclusive end endpoint.
                end_column EndColumn: Integer => Number;
            }
        }
    };
}
