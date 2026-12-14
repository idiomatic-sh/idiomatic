//! Rule-language spellings of this relation and its columns.

use super::item::Declaration;
use crate::catalog::collections::relations::interface::RelationDeclaration;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::PackageDependencyColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// Identity paired with this spelling in the catalog.
pub(crate) const ID: crate::catalog::types::Relation = Declaration::ID;

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("package-dependency");

/// The spelling of one typed column.
pub(crate) const fn column_name(
    column: <<Declaration as RelationDeclaration>::Item as RelationsItem>::Column,
) -> NameRef<'static> {
    match column {
        PackageDependencyColumn::Source => constants::SOURCE,
        PackageDependencyColumn::Target => constants::TARGET,
        PackageDependencyColumn::Binding => constants::BINDING,
        PackageDependencyColumn::Package => constants::PACKAGE,
        PackageDependencyColumn::Kind => constants::KIND,
        PackageDependencyColumn::Condition => wrap_name_ref("condition"),
        PackageDependencyColumn::Optional => wrap_name_ref("optional"),
        PackageDependencyColumn::Origin => constants::ORIGIN,
        PackageDependencyColumn::Requirement => wrap_name_ref("requirement"),
        PackageDependencyColumn::Exact => wrap_name_ref("exact"),
        PackageDependencyColumn::Branch => wrap_name_ref("branch"),
        PackageDependencyColumn::Tag => wrap_name_ref("tag"),
        PackageDependencyColumn::Revision => wrap_name_ref("revision"),
        PackageDependencyColumn::Interpreter => wrap_name_ref("interpreter"),
        PackageDependencyColumn::Catalog => wrap_name_ref("catalog"),
        PackageDependencyColumn::Replacement => wrap_name_ref("replacement"),
    }
}
