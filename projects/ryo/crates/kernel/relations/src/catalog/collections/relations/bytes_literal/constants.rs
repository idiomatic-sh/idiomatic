//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::BytesLiteralColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("bytes-literal");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        BytesLiteralColumn::Occurrence => constants::OCCURRENCE,
        BytesLiteralColumn::Owner => constants::OWNER,
        BytesLiteralColumn::HexValue => wrap_name_ref("hex-value"),
        BytesLiteralColumn::File => constants::FILE,
        BytesLiteralColumn::Span => constants::SPAN,
    }
}
