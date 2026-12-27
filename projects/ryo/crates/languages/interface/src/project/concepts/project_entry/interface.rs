//! Collect candidate paths from a project.
use crate::author::types::ProjectEntries;
use crate::connection::concepts::manifest::types::ProjectRequest;
/// Presence of the derived project model evaluated by a `reads!` reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManifestModel<T> {
    /// Derived model is available and ready for row emission.
    Present(T),
    /// Derived model is absent for this project request; skip reading.
    Absent,
}

/// Control-flow outcome of a single declarative `reads!` scope or loop iteration.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadStep {
    /// Body finished without failing a `require` guard.
    Completed,
    /// A `require` guard exited the current scope early.
    Skipped,
}

/// Append extra observation paths for a repository request.
pub type EntryWriter<P> = fn(&P, &ProjectRequest<'_>, &mut ProjectEntries);

/// Whether the provider needs paths observed before project resolution.
#[derive(Debug)]
pub enum ProjectEntrySource<'p, P: ?Sized> {
    /// No paths to append. Other providers' entries stay untouched.
    Absent,
    /// A borrowed provider and its typed entry writer.
    Provider(&'p P, EntryWriter<P>),
}

/// Append the selected provider's observation paths to the shared buffer.
pub trait ProjectEntryServicePort: Send + Sync {
    /// Completed append issued by the selected collector.
    type Receipt;
    /// Record paths added by one writer, before deduplication.
    fn finish(&self, receipt: Self::Receipt);
    /// Bind a borrowed provider for the duration of a repository request.
    type Collector<'a, P>: From<(&'a Self, ProjectEntrySource<'a, P>)> + CollectServicePort
    where
        Self: 'a,
        P: ?Sized + 'a;
}
/// A scoped collector linked to one provider.
pub trait CollectServicePort {
    /// Preserve existing paths, writer order and duplicates until shared deduplication.
    fn collect(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries);
}
