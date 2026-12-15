//! Rule-language spellings of this relation and its columns.
use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::interface::RelationsItem;
use crate::catalog::{constants, types as catalog_types};
use crate::catalog::{
    schema::PackageDependencyColumn,
    types::{NameRef, Relation},
};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = catalog_types::wrap_name_ref("package-dependency");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        PackageDependencyColumn::Source => NameRef::SOURCE,
        PackageDependencyColumn::Target => constants::TARGET,
        PackageDependencyColumn::Binding => constants::BINDING,
        PackageDependencyColumn::Package => constants::PACKAGE,
        PackageDependencyColumn::Kind => constants::KIND,
        PackageDependencyColumn::Condition => catalog_types::wrap_name_ref("condition"),
        PackageDependencyColumn::Optional => catalog_types::wrap_name_ref("optional"),
        PackageDependencyColumn::Origin => constants::ORIGIN,
        PackageDependencyColumn::Requirement => catalog_types::wrap_name_ref("requirement"),
        PackageDependencyColumn::Exact => catalog_types::wrap_name_ref("exact"),
        PackageDependencyColumn::Branch => catalog_types::wrap_name_ref("branch"),
        PackageDependencyColumn::Tag => catalog_types::wrap_name_ref("tag"),
        PackageDependencyColumn::Revision => catalog_types::wrap_name_ref("revision"),
        PackageDependencyColumn::Interpreter => catalog_types::wrap_name_ref("interpreter"),
        PackageDependencyColumn::Catalog => catalog_types::wrap_name_ref("catalog"),
        PackageDependencyColumn::Replacement => catalog_types::wrap_name_ref("replacement"),
    }
}
