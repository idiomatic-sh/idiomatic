//! A worker hands its chosen policy to the file factory for the duration of one session.

/// Keep the worker recorder paired with the selected driver demand.
#[derive(Debug)]
pub struct FileLoan<'a, I, D> {
    /// The instrument used for outer requests.
    pub(super) observer: &'a I,
    /// The producer with the worker frame and both input ports borrowed.
    pub(super) demand: D,
}

impl<'a, I, D> From<(&'a I, D)> for FileLoan<'a, I, D> {
    fn from(parts: (&'a I, D)) -> Self {
        Self {
            observer: parts.0,
            demand: parts.1,
        }
    }
}
