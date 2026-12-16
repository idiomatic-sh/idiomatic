//! The immutable output of kernel preparation.
use crate::kernels::concepts::recipe::types::StepRecipe;

/// Immutable operator-specific record shared through the prepared graph.
///
/// The recipe's constructor belongs to the kernel that prepared it.
///
/// ```compile_fail,E0423
/// use ryo_operators::kernel_prepare::types::PreparedStep;
/// fn forged() -> PreparedStep { PreparedStep(todo!()) }
/// ```
///
/// Owning the step does not grant mutable access to its internal recipe.
///
/// ```compile_fail,E0599
/// use ryo_operators::kernel_prepare::types::PreparedStep;
/// fn edit(step: &mut PreparedStep) { let _ = step.as_mut(); }
/// ```
#[derive(Debug)]
pub struct PreparedStep(pub(crate) StepRecipe);

impl AsRef<StepRecipe> for PreparedStep {
    fn as_ref(&self) -> &StepRecipe {
        &self.0
    }
}
