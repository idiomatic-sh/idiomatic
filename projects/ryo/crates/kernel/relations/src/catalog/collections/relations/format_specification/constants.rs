//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::FormatSpecificationColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("format-specification");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        FormatSpecificationColumn::Id => constants::ID,
        FormatSpecificationColumn::Ordinal => constants::ORDINAL,
        FormatSpecificationColumn::ParentOrdinal => constants::PARENT_ORDINAL,
        FormatSpecificationColumn::Origin => constants::ORIGIN,
        FormatSpecificationColumn::SourceKind => catalog_types::wrap_name_ref("source-kind"),
        FormatSpecificationColumn::Value => constants::VALUE,
        FormatSpecificationColumn::Outcome => constants::OUTCOME,
        FormatSpecificationColumn::InvalidType => catalog_types::wrap_name_ref("invalid-type"),
        FormatSpecificationColumn::Selector => catalog_types::wrap_name_ref("selector"),
        FormatSpecificationColumn::Conversion => constants::CONVERSION,
        FormatSpecificationColumn::File => constants::FILE,
        FormatSpecificationColumn::Span => constants::SPAN,
    }
}
