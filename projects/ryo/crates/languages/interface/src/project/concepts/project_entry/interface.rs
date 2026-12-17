//! Collect candidate paths from a project.
use crate::author::types::ProjectEntries;
use crate::connection::concepts::manifest::types::ProjectRequest;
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
    /// Measurement token for the selected writer.
    type Start;
    /// Start measuring provider work only when a writer is present.
    fn begin(&self) -> Self::Start;
    /// Record paths added by one writer, before deduplication.
    fn finish(&self, start: Self::Start, added: usize);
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
