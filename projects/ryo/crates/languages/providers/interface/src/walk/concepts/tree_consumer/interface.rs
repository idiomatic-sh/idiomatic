//! Scoped traversal consumer bound to one borrowed native syntax tree.

use crate::ByteSpan;
use crate::connection::errors::WalkError;
use crate::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use crate::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort;

/// Engine consumer invoked once per parsed file inside the parser's storage scope.
pub trait TreeConsumerServicePort: Sized {
    /// Engine-supplied lexical scope resolver port for providers that resolve lexical bindings.
    type Scopes: LexicalScopeServicePort;

    /// Clone a lightweight handle to the engine-supplied lexical scope resolver.
    fn lexical_scopes(&self) -> Self::Scopes;

    /// Engine-supplied flat-tree invariant validator for flat preorder parser adapters.
    type FlatTreeValidator: FlatTreeValidatorServicePort;

    /// Clone a lightweight handle to the engine-supplied flat-tree invariant validator.
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator;

    /// Emit unreported per-file telemetry if a file skips or fails before walking.
    fn finish_unreported(&mut self);

    /// Receive a syntax error span reported by the parser before rejecting a file.
    fn syntax_diagnostic(&mut self, span: ByteSpan);

    /// Single-file walk session bound to this consumer and one live accepted native tree view.
    ///
    /// Invoking `Walk` irrevocably establishes `SyntaxAcceptance::Accepted` for the file;
    /// rejected files must use `LexicalWalk` (or no walk) instead.
    type Walk<'a, T: SyntaxTreeServicePort + 'a>: TreeWalkServicePort + From<(&'a mut Self, &'a T)>
    where
        Self: 'a;

    /// Single-file lexical walk session for rejected files when the provider still exposes lexical facts.
    type LexicalWalk<'a, L: LexicalFileServicePort + 'a>: TreeWalkServicePort
        + From<(&'a mut Self, &'a L)>
    where
        Self: 'a;
}

/// Bound single-file walk operating over the already-bound native syntax tree.
pub trait TreeWalkServicePort {
    /// Execute the walk over the already-bound native syntax tree.
    ///
    /// # Errors
    /// Propagates rejection or failure during traversal or evaluation.
    fn run(&mut self) -> Result<(), WalkError>;
}
