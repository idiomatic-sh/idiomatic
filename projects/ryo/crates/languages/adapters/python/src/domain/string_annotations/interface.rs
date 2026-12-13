//! The `string_annotations` concept's interface.

use super::types::{FormImports, FormSource};
use crate::domain::model_lexical::types::TypedTree;
use crate::domain::node_projection::types::StringSite;
use crate::domain::semantic_syntax::types::TypeContext;
use ryo_language::Position;

/// The `string_annotations` concept interface.
pub(crate) trait StringAnnotations {
    /// Writes into `imports` the aliases of `aliases` that bring a name of a module with typing forms.
    fn form_imports(
        &self,
        tree: TypedTree<'_, '_>,
        aliases: &[Position],
        imports: &mut FormImports,
    );

    /// Whether the string at `site` stands where the language reads a type expression.
    fn type_position(&self, source: &mut FormSource<'_, '_, '_>, site: StringSite) -> TypeContext;

    /// Writes into `hosts` the places of the strings among `sites` that the language reads as type expressions.
    fn type_strings(
        &self,
        source: &mut FormSource<'_, '_, '_>,
        sites: &[StringSite],
        hosts: &mut Vec<Position>,
    );
}
