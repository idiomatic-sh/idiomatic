//! What the `syntax` port asks of the outside: JSON text and the dialect it is read as in,
//! the file tree writer populated out.

use super::types::SyntaxSource;
use crate::domain::file_view::types::{Decodings, OpenConstruct};
use crate::domain::syntax::types::Dialect;
use ryo_language::FileTreeWriter;

/// What every `syntax` adapter implements.
pub(crate) trait SyntaxOutboundPort<I: ryo_language::Instruments>: Send + Sync {
    /// Reads JSON text into the file tree `builder` builds, reusing `decodings` and `open`.
    fn read(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        decodings: &mut Decodings,
        open: &mut Vec<OpenConstruct>,
        builder: &mut FileTreeWriter<'_, I>,
    );
}
