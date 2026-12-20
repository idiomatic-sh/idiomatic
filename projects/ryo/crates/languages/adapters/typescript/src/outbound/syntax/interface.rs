//! Parser extensions for embedded dialects and regular-expression projections.
use crate::domain::file_view::types::{ParserScratch, PatternFacts, SemanticFacts, WalkBuffers};
use crate::domain::syntax::types::Dialect;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort;
use ryo_language::{FileColumns, NameText, TreeReadServicePort as TreeRead};
/// Additional dialect and semantic projections selected with the syntax reader.
pub(crate) trait SyntaxOutboundPort: Sized + Send + Sync + 'static {
    /// Reader bound to the host-selected script grammar, writer and reusable parser storage.
    type Script<'a, Tree: TreeRead>: ScriptReadServicePort<Self, Tree>
        + From<(
            &'a Self,
            &'a mut Tree,
            &'a mut ParserScratch<Self::Projection>,
            Dialect,
        )>;
    /// One request for analysis of the parser's live program.
    type Analysis: Send;
    /// Consume the live program on the first binding, flow or pattern fill.
    fn analyze(&self, program: Self::Analysis, buffers: &mut WalkBuffers);
    /// Retained parser storage that subsequent passes can borrow.
    type Projection: Default + Send + 'static;
    /// Release oversized parser buffers at the end of the file.
    fn release(&self) -> fn(&mut Self::Projection);
    /// Lazily parses regular-expression patterns from `tree` and `text`, assigning synthetic
    /// pattern node positions in the high-bit namespace.
    fn read_patterns(
        &self,
        text: ByteSlice<'_>,
        tree: &FileColumns,
        semantics: &SemanticFacts,
        out: &mut PatternFacts,
    );

    /// Declares identifier classification for source-word screening.
    fn source_words(&self) -> SourceWords;

    /// Classifies candidate texts as identifiers or non-identifiers for source-word screening.
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]);
}

/// Lend the completed writer and file-local analysis input before releasing parser storage.
pub(crate) trait ScriptReadServicePort<S: SyntaxOutboundPort, Tree: TreeRead>:
    ReadServicePort
{
    /// Deliver one file while the selected parser still owns its program.
    fn read_with(
        &mut self,
        request: &WalkRequest<'_>,
        visit: impl for<'f> FnOnce(&'f mut Tree, &'f mut WalkBuffers, Option<S::Analysis>),
    ) -> Result<(), WalkError>;
}
