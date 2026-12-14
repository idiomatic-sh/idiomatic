//! Rule-language spellings of this relation and its columns.

use super::item::Schema;
use crate::catalog::constants;
use crate::catalog::interface::RelationsItem;
use crate::catalog::types::AnnotationEvaluationColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("annotation-evaluation");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: <Schema as RelationsItem>::Column) -> NameRef<'static> {
    match column {
        AnnotationEvaluationColumn::Id => constants::ID,
        AnnotationEvaluationColumn::Root => constants::ROOT,
        AnnotationEvaluationColumn::Evaluation => wrap_name_ref("evaluation"),
        AnnotationEvaluationColumn::Mode => wrap_name_ref("mode"),
        AnnotationEvaluationColumn::File => constants::FILE,
    }
}
