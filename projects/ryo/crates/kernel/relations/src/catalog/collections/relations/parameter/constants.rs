//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::ParameterColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("parameter");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        ParameterColumn::Id => constants::ID,
        ParameterColumn::Kind => constants::KIND,
        ParameterColumn::Refinement => constants::REFINEMENT,
        ParameterColumn::Name => constants::NAME,
        ParameterColumn::Ordinal => constants::ORDINAL,
        ParameterColumn::Owner => constants::OWNER,
        ParameterColumn::File => constants::FILE,
        ParameterColumn::Span => constants::SPAN,
    }
}
