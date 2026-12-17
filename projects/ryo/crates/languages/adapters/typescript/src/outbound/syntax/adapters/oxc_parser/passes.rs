//! Private traversals over the same OXC parser instance.
use crate::domain::file_view::types::WalkBuffers;
pub(super) mod arena;
pub(super) mod flow;
pub(super) mod patterns;
pub(super) mod projection;
pub(super) mod semantics;
pub(super) mod writer;

/// Parser passes share the admitted source reader and observer.
pub(super) struct SyntaxOxcPassReader<'a, I, T> {
    /// The observer for this file.
    pub(super) instruments: &'a I,
    /// Reads the valid UTF-8 source prefix.
    pub(super) source: &'a T,
}
/// Numbering additionally borrows the worker's roles and this file's tree output.
pub(super) struct SyntaxOxcWriterReader<'a, I, T, R, D, Tree> {
    /// Parser traversals selected for the admitted file.
    pub(super) instruments: &'a I,
    /// The selected reader of file text.
    pub(super) source: &'a T,
    /// Field policy for each child.
    pub(super) roles: &'a R,
    /// Literal decoder.
    pub(super) decoder: &'a D,
    /// Receives syntax and diagnostics.
    pub(super) builder: &'a mut Tree,
    /// Reused numbering buffers.
    pub(super) buffers: &'a mut WalkBuffers,
}

impl<'a, I, T> From<(&'a I, &'a T)> for SyntaxOxcPassReader<'a, I, T> {
    fn from((instruments, source): (&'a I, &'a T)) -> Self {
        Self {
            instruments,
            source,
        }
    }
}
impl<'a, I, T, R, D, Tree>
    From<(
        &'a I,
        &'a T,
        &'a R,
        &'a D,
        &'a mut Tree,
        &'a mut WalkBuffers,
    )> for SyntaxOxcWriterReader<'a, I, T, R, D, Tree>
{
    fn from(
        (instruments, source, roles, decoder, builder, buffers): (
            &'a I,
            &'a T,
            &'a R,
            &'a D,
            &'a mut Tree,
            &'a mut WalkBuffers,
        ),
    ) -> Self {
        Self {
            instruments,
            source,
            roles,
            decoder,
            builder,
            buffers,
        }
    }
}
