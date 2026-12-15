//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::BindingShadowColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("binding-shadow");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        BindingShadowColumn::Binding => constants::BINDING,
        BindingShadowColumn::Previous => catalog_types::wrap_name_ref("previous"),
        BindingShadowColumn::Scope => constants::SCOPE,
        BindingShadowColumn::PreviousScope => catalog_types::wrap_name_ref("previous-scope"),
        BindingShadowColumn::Phase => constants::PHASE,
        BindingShadowColumn::Relationship => catalog_types::wrap_name_ref("relationship"),
        BindingShadowColumn::File => constants::FILE,
    }
}
