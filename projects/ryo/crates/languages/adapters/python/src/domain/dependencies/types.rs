//! The project worker for manifest dependencies.

/// Read a repository relation with the worker selected by the project.
#[derive(Debug)]
pub(crate) struct DependencyReader<'i, I> {
    /// The project worker's instruments.
    pub(crate) instruments: &'i I,
}
