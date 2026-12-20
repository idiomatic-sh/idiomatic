pub struct Boxed<T>(pub T);
pub struct Holder<T>(pub T);
pub trait LocalWrap {}
impl<U> LocalWrap for Boxed<U> {}
pub mod interface {
    pub trait HoldPort {
        type Held;
        fn held(&self) -> &Self::Held;
    }
}
impl<T: LocalWrap> interface::HoldPort for Holder<T> {
    type Held = T;
    fn held(&self) -> &Self::Held {
        &self.0
    }
}
