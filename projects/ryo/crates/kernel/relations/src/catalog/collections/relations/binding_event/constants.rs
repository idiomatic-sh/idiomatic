//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::BindingEventColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("binding-event");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        BindingEventColumn::Occurrence => constants::OCCURRENCE,
        BindingEventColumn::Name => constants::NAME,
        BindingEventColumn::Scope => constants::SCOPE,
        BindingEventColumn::Phase => constants::PHASE,
        BindingEventColumn::Kind => constants::KIND,
        BindingEventColumn::Ordinal => constants::ORDINAL,
        BindingEventColumn::File => constants::FILE,
        BindingEventColumn::Span => constants::SPAN,
        BindingEventColumn::Lexical => constants::LEXICAL,
    }
}
