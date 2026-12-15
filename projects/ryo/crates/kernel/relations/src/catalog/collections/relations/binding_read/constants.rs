//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::BindingReadColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("binding-read");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        BindingReadColumn::Reference => constants::REFERENCE,
        BindingReadColumn::Name => constants::NAME,
        BindingReadColumn::Scope => constants::SCOPE,
        BindingReadColumn::Phase => constants::PHASE,
        BindingReadColumn::Context => NameRef::CONTEXT,
        BindingReadColumn::State => catalog_types::wrap_name_ref("state"),
        BindingReadColumn::SinceMajor => constants::SINCE_MAJOR,
        BindingReadColumn::SinceMinor => constants::SINCE_MINOR,
        BindingReadColumn::File => constants::FILE,
        BindingReadColumn::Span => constants::SPAN,
    }
}
