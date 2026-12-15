//! Construct the labels component for one worker.

/// Select Python's ordered fields.
pub(crate) const fn new() -> impl super::interface::Labels + Copy + Send + Sync + 'static {
    super::service::LabelsService
}
