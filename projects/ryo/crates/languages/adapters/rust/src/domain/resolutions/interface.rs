//! Contract for the `resolutions` domain concept.

use ryo_language::Tree;

/// Operations provided by the `resolutions` domain concept.
pub(crate) trait ResolutionsServicePort {
    /// Resolve unqualified type names in the current file.
    fn resolves_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ResolvesRow>,
    );

    /// The one name the path type at `at` writes: a type of a path of a single name, with no qualifier before it.
    fn plain_type_name(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Symbol>;

    /// The declaration, import or type parameter that binds `name` where the element at `at` is written: the innermost scope that binds
    /// it wins.
    fn binding_of(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
        name: ryo_language::Symbol,
    ) -> Option<ryo_language::Position>;

    /// What holds the element at `at`: the nearest item it is written in, else the file.
    fn holder(&self, tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId;
}
