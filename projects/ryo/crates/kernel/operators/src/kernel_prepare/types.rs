//! The immutable output of kernel preparation.
use crate::kernels::concepts::recipe::types::StepRecipe;

/// Stable domain identifier distinguishing independently constructed recipe binders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BinderId(pub(crate) u64);

/// Monotonic per-binder sequence number for active compilation scopes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ScopeSequence(pub(crate) u64);

/// Binder-issued identifier for one active preparation compilation scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CompileScopeId {
    /// Binder instance identity distinguishing independently constructed binders.
    pub(crate) owner: BinderId,
    /// Monotonic sequence number allocated by `owner`.
    pub(crate) sequence: ScopeSequence,
}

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

/// Crate-internal wrapper for constructing a [`PreparedStep`] from an operator binding.
#[derive(Debug)]
pub(crate) struct BuiltStep(pub(crate) PreparedStep);
