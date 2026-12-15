//! Optional edges over existing physical native lexer-token identities.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::TokenLink;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = TokenLink;
}

/// Declare optional token metadata without a second token population.
#[macro_export]
#[doc(hidden)]
macro_rules! token_link {
    (@marker) => {
        /// One physical lexical successor, matched delimiter, or enclosing delimiter edge.
        #[derive(Clone, Copy, Debug)]
        pub struct TokenLink;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
            item TokenLink,
            row { /// One directed lexical edge.
                TokenLinkRow },
            column { /// Typed token-link columns.
                TokenLinkColumn },
            expected { /// Independently expected token links.
                TokenLinkExpectedRow },
            class Lexical,
            scope File,
            notes Unneeded,
            form Filled(Many(Source)),
            size PerElement,
            keys [Source, Target],
            columns {
                /// Existing native source token identity.
                source Source: NodeId => Node;
                /// Existing native target token identity; absent edges have no row.
                target Target: NodeId => Node;
                /// next-token, matching-delimiter (opener to closer), or enclosing-delimiter (token to opener).
                link_kind LinkKind: Symbol => Symbol;
                /// Containing file.
                file File: FileId => File;
                /// Source-token span, not a synthesized combined interval.
                span Span: ByteSpan => Span;
            }
        }
    };
}
