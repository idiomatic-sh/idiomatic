//! TypeScript `expression_shape` rows: each node under the file's root and the class of nodes structurally equal to it, from the
//! file's shapes. The root is the file, which no other node equals.

use crate::domain::expression_shapes::interface::ExpressionShapes as _;
use crate::domain::expression_shapes::service::ExpressionShapesService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;

/// Reads the `expression-shape` rows of one TypeScript file; a tree the parser could not read completely gives none.
pub(crate) struct ExpressionShapeItem<I>(core::marker::PhantomData<I>);

// The engine fills `expression-shape` from the walked file: every row of the file, or none and the part it could not read.
ryo_language::fills! {
    ExpressionShapeItem<I> => ryo_language::ExpressionShape, file('f, TypeScriptFile<'f, I>)
    readers(names: NameFacts) |file, words, rows, kit| {
        ExpressionShapesService::new(kit, names).expression_shape_rows(file, words, rows);
    }
}
