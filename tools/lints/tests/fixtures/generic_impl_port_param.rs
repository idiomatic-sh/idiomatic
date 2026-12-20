pub struct Outer<S>(pub S);
pub mod interface {
    pub trait SubServicePort {
        fn count(&self) -> foreign::Count;
    }
    pub trait OuterServicePort {
        type Sub: SubServicePort;
        fn sub(&self) -> &Self::Sub;
    }
}
impl<S: interface::SubServicePort> interface::OuterServicePort for Outer<S> {
    type Sub = S;
    fn sub(&self) -> &Self::Sub {
        &self.0
    }
}
