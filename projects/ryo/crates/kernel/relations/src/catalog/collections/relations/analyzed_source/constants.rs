//! Rule-language spellings of this relation and its columns.

use crate::catalog::constants;
use crate::catalog::types::AnalyzedSourceColumn;
use crate::catalog::types::{NameRef, wrap_name_ref};

/// The relation spelling accepted in queries and printed in listings.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("analyzed-source");

/// The spelling of one typed column.
pub(crate) const fn column_name(column: AnalyzedSourceColumn) -> NameRef<'static> {
    match column {
        AnalyzedSourceColumn::Path => constants::PATH,
    }
}
