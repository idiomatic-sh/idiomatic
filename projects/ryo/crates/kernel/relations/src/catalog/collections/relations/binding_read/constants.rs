//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::BindingReadColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("binding-read");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        BindingReadColumn::Reference => constants::REFERENCE,
        BindingReadColumn::Name => constants::NAME,
        BindingReadColumn::Scope => constants::SCOPE,
        BindingReadColumn::Phase => constants::PHASE,
        BindingReadColumn::Context => constants::CONTEXT,
        BindingReadColumn::State => wrap_name_ref("state"),
        BindingReadColumn::SinceMajor => constants::SINCE_MAJOR,
        BindingReadColumn::SinceMinor => constants::SINCE_MINOR,
        BindingReadColumn::File => constants::FILE,
        BindingReadColumn::Span => constants::SPAN,
    }
}
