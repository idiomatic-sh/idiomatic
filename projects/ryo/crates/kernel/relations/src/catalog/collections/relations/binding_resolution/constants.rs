//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::BindingResolutionColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("binding-resolution");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        BindingResolutionColumn::Reference => constants::REFERENCE,
        BindingResolutionColumn::Event => wrap_name_ref("event"),
        BindingResolutionColumn::Kind => constants::KIND,
        BindingResolutionColumn::Scope => constants::SCOPE,
        BindingResolutionColumn::Lexical => constants::LEXICAL,
        BindingResolutionColumn::Depth => constants::DEPTH,
        BindingResolutionColumn::Ordinal => constants::ORDINAL,
        BindingResolutionColumn::Context => constants::CONTEXT,
        BindingResolutionColumn::File => constants::FILE,
        BindingResolutionColumn::Span => constants::SPAN,
    }
}
