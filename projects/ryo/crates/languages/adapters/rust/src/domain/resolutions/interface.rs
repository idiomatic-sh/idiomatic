//! Contract for the `resolutions` domain concept.
use super::types::LexicalBinding;
use super::types::PlainTypeName;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::RustTree;
use crate::domain::spelling::types::RustSpelling;
use ryo_language::Dictionary;
use ryo_language::NodeId;
use ryo_language::Position;
use ryo_language::ResolvesRow;

/// Operations provided by the `resolutions` domain concept.
pub(crate) trait ResolutionsServicePort {
    /// Resolve unqualified type names in the current file.
    fn resolves_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = ResolvesRow>;

    /// The one name the path type at `at` writes: a type of a path of a single name, with no qualifier before it.
    fn plain_type_name(&self, tree: &RustTree<'_>, at: Position) -> PlainTypeName;

    /// The declaration, import or type parameter that binds `name` where the element at `at` is written: the innermost scope that binds
    /// it wins.
    fn binding_of(&self, tree: &RustTree<'_>, at: Position, name: RustSpelling) -> LexicalBinding;

    /// What holds the element at `at`: the nearest item it is written in, else the file.
    fn holder(&self, tree: &RustTree<'_>, at: Position) -> NodeId;
}
