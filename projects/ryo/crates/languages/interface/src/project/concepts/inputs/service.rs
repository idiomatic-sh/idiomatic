//! Bind one language dependency to the selected recorder.

use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;
use instrumentation::{Instruments, PointName};

/// Typed, single-use binding of a project input to its caller’s recorder.
///
/// Only the observer is cloned. The selected constructor takes the original kit.
pub(super) struct ProjectInputsService<I, F, C, S, Registration> {
    /// Recorder selected at the boundary.
    kit: I,
    /// Classifier constructor supplied by the root.
    files: F,
    /// Observation policy constructor supplied by the root.
    context: C,
    /// Shape index constructor supplied by the root.
    shapes: S,
    /// Application-selected provider registration.
    registration: Registration,
}

impl<I, F, C, S, Registration> ProjectInputsService<I, F, C, S, Registration>
where
    I: Instruments,
{
    /// Bind the constructors before the caller requests a service.
    pub(super) const fn new(
        kit: I,
        files: F,
        context: C,
        shapes: S,
        registration: Registration,
    ) -> Self {
        Self {
            kit,
            files,
            context,
            shapes,
            registration,
        }
    }
}

impl<I, F, C, S, Registration, Binding, Files, Context, Index>
    super::interface::ProjectInputsServicePort for ProjectInputsService<I, F, C, S, Registration>
where
    I: Instruments,
    F: FnOnce(I) -> Files,
    C: FnOnce(I) -> Context,
    S: FnOnce(I) -> Index,
    Registration: FnOnce(I) -> Binding,
    Files: FilesServicePort + Send + Sync + 'static,
    Context: ProjectContextServicePort + Send + Sync + 'static,
    Index: crate::author::concepts::shapes::interface::ShapesServicePort + Send + Sync + 'static,
{
    type Registration = Binding;
    fn registration(self) -> Self::Registration {
        (self.registration)(self.kit)
    }
    fn files(self) -> impl FilesServicePort + Send + Sync + 'static {
        self.kit.clone().measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectInputsService.files)
            )),
            || (self.files)(self.kit),
        )
    }

    fn context(self) -> impl ProjectContextServicePort + Send + Sync + 'static {
        self.kit.clone().measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectInputsService.context)
            )),
            || (self.context)(self.kit),
        )
    }

    fn shapes(
        self,
    ) -> impl crate::author::concepts::shapes::interface::ShapesServicePort + Send + Sync + 'static
    {
        self.kit.clone().measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectInputsService.shapes)
            )),
            || (self.shapes)(self.kit),
        )
    }
}
