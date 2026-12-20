use core::ops::Deref;
pub struct Holder<C>(pub C);
pub mod interface {
    pub trait OuterServicePort {
        type Held;
        fn held(&self) -> &Self::Held;
    }
}
impl<C> interface::OuterServicePort for Holder<C>
where
    C: Deref<Target = [foreign::Count]>,
{
    type Held = C;
    fn held(&self) -> &Self::Held {
        &self.0
    }
}
