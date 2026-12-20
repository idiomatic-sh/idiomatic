use core::ops::Deref;
pub struct Holder<C>(pub C);
pub mod interface {
    pub trait SubServicePort {
        fn count(&self) -> foreign::Count;
    }
    pub trait OuterServicePort {
        type Handle;
        fn handle(&self) -> &Self::Handle;
    }
}
impl<C, S> interface::OuterServicePort for Holder<C>
where
    C: Deref<Target = S>,
    S: interface::SubServicePort,
{
    type Handle = C;
    fn handle(&self) -> &Self::Handle {
        &self.0
    }
}
