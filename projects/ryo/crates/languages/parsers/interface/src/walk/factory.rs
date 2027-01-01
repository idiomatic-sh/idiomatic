//! Component factory constructing the measured flat preorder traversal service.

use super::concepts::visitor::interface::VisitorServicePort;
use super::interface::WalkServicePort;
use super::service::WalkService;
use instrumentation::Instruments;

/// Construct the flat preorder walk service bound to `instruments` and `visitor`.
#[must_use = "use the constructed walk service to traverse flat preorder trees"]
pub fn new<'a, K, F, V>(
    instruments: impl Instruments + 'a,
    visitor: &'a mut V,
) -> impl WalkServicePort<K, F, Error = V::Error> + 'a
where
    K: Copy + 'a,
    F: Copy + 'a,
    V: VisitorServicePort<K, F> + 'a,
{
    WalkService::new(instruments, visitor)
}
