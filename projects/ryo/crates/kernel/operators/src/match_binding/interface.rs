//! Bind a scalar matcher for repeated tests in one active file.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::scalar_match::interface::ScalarMatchServicePort;

/// Borrow the selected comparison worker and its file for one scan.
pub trait MatchBindingServicePort {
    /// Keep the file borrowed so its dictionary cannot be replaced during a scan.
    fn matcher<'a>(
        &'a self,
        file: &'a mut impl FileResourcesServicePort,
    ) -> impl ScalarMatchServicePort + 'a;
}
