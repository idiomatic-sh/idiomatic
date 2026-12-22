//! Contract for the `attribute_paths` domain concept.
use super::types::PathExtent;
use crate::domain::file_view::types::FileParts;
use ryo_language::AttributePathRow;
use ryo_language::Dictionary;
use ryo_language::Position;

use crate::domain::file_view::types::RustTree;
use crate::domain::spelling::types::Names as NameBuffer;
use crate::domain::spelling::types::RustSpelling;

/// Operations provided by the `attribute_paths` domain concept.
pub(crate) trait AttributePathsServicePort {
    /// Stream attribute paths in the order in which they are written.
    fn attribute_path_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = AttributePathRow> + 'a;

    /// The paths the element at `at` writes when it is part of an attribute: the path of a meta (the outermost path node, not one of
    /// its qualifiers), or every path written among the tokens directly in a token tree, a run of segments joined by `::` with an
    /// optional leading `::`. Any other element writes none.
    fn written_paths<'a>(
        &'a self,
        tree: &'a RustTree<'a>,
        at: Position,
    ) -> impl Iterator<Item = PathExtent> + 'a;

    /// The name a path is written as: the text of each of its tokens but whitespace and comments, in order. A segment keeps the `r#`
    /// it is written with; a token tree's `::`, two `:` tokens, reads `::`.
    fn path_name(
        &self,
        tree: &RustTree<'_>,
        symbols: &mut NameBuffer,
        path: PathExtent,
    ) -> RustSpelling;
}
