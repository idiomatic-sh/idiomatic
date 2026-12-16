//! A binding result can carry a prepared step or literals awaiting interning.
use crate::kernel_prepare::types::PreparedStep;
use crate::operator_catalog::types::SharedRows;

/// The selected recipe before assigning worker-specific literal IDs.
#[derive(Debug)]
pub enum SelectedRecipe {
    /// No literal table is required.
    Ready(PreparedStep),
    /// Resolve each cell in row order against this worker's dictionary.
    Rows(SharedRows),
}
