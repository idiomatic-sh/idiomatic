//! One live parse borrow.
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
/// Engine state.
pub trait TreeConsumerServicePort: Sized {
    /// Reset file counters.
    fn begin_file(&mut self);
    /// Bound walk.
    type Walk<'a, T: SyntaxTreeServicePort + 'a>: TreeWalkServicePort + From<(&'a mut Self, &'a T)>
    where
        Self: 'a;
}
/// Bound consumer.
pub trait TreeWalkServicePort {
    /// Deliver selected productions.
    /// # Errors
    /// Propagates visitor refusals.
    fn walk(&mut self) -> Result<(), WalkError>;
}
