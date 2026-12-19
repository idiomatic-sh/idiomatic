//! The `document_link` relation: a link in a document, with its enclosing node and target as written.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::DocumentLink;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = DocumentLink;
}

/// The declaration of `document_link`: its columns, named once, handed to the macro that makes of them what a relation is.
#[macro_export]
#[doc(hidden)]
macro_rules! document_link {
    (@marker) => {
        /// `document_link`, one item of the `relations` collection.
        #[derive(Clone, Copy, Debug)]
        pub struct DocumentLink;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item DocumentLink,
            row {
                /// One row of `document_link`.
                DocumentLinkRow
            },
            column {
                /// The columns of `document_link`.
                DocumentLinkColumn
            },
            expected {
                /// One row of `document_link` as a fixture states it.
                DocumentLinkExpectedRow
            },
            class Document,
            scope File,
            notes Unneeded,
            form Filled(Unique(Id)),
            size PerElement,
            keys [Id],
            columns {
                /// The link node: its file and where it starts.
                id Id: NodeId => Node;
                /// Enclosing section/prose/document node.
                owner Owner: NodeId => Node;
                /// Link target / path as written.
                target Target: Symbol => Symbol;
                /// The file it is in.
                file File: FileId => File;
                /// Where the link is.
                span Span: ByteSpan => Span;
            }
        }
    };
}
