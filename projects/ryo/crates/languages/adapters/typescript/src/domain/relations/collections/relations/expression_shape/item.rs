//! TypeScript `expression_shape` rows: each node under the file's root and the class of nodes structurally equal to it, from the
//! file's shapes. The root is the file, which no other node equals.

use crate::domain::expression_shapes::interface::ExpressionShapesServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `expression-shape` rows of one TypeScript file; a tree the parser could not read completely gives none.
pub(super) struct ExpressionShapeItem<I, E> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound expression shapes operations.
    shapes: E,
}

impl<I, E> ExpressionShapeItem<I, E> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, shapes: E) -> Self {
        Self {
            instruments,
            shapes,
        }
    }
}

// The engine fills `expression-shape` from the walked file: every row of the file, or none and the part it could not read.
impl<I, E> FillItem for ExpressionShapeItem<I, E>
where
    I: Instruments,
    E: ExpressionShapesServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::ExpressionShape;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method ExpressionShapeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.shapes.expression_shape_rows(file, words, rows);
        }
    }
}
