//! Marker for projects that only support whole-repository resolution.
/// Uninhabited `PerFileServicePort` marker for languages that only resolve project relations
/// across the whole repository.
///
/// Setting `type PerFile = NoPerFileReader` makes returning `PerFileHandle::Supported` from
/// `ProviderServicePort::per_file` statically impossible at compile time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPerFileReader {}
