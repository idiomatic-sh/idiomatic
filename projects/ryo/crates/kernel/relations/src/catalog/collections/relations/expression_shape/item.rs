//! Collision-safe classes of structurally equal parsed expressions.
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::schema::ExpressionShape;

/// The member whose columns this entry names and whose rows it encodes.
pub(crate) struct Declaration;

impl RelationDeclaration for Declaration {
    type Item = ExpressionShape;
}

/// Declare structural identity without exposing hashes or parser-library types.
#[macro_export]
#[doc(hidden)]
macro_rules! expression_shape {
    (@marker) => {
        /// One expression and its opaque file-local structural class.
        #[derive(Clone, Copy, Debug)]
        pub struct ExpressionShape;
    };
    ($callback:path $(, $($extra:tt)*)?) => {
        $callback! {
            $( $($extra)* )?
         item ExpressionShape,
         row { /// One known expression class.
          ExpressionShapeRow },
         column { /// Structural identity columns.
          ExpressionShapeColumn },
         expected { /// Independently specified structural identity.
          ExpressionShapeExpectedRow },
         class Code,
         scope File,
         notes Unneeded,
         form Filled(Many(Id)),
         size PerElement,
         keys [Id],
         columns {
          /// The original expression occurrence.
          id Id: NodeId=>Node;
          /// An opaque real syntax representative in the same file. Compare with file; never interpret it as a hash or source order.
          shape Shape: NodeId=>Node;
          /// The source file defining this class namespace.
          file File: FileId=>File;
          /// The original expression extent; normalization never rewrites source positions.
          span Span: ByteSpan=> Span;
         }
        }
    };
}
