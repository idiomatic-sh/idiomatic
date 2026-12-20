pub struct Outer<S>(pub S);
pub mod interface {
    pub trait SubServicePort: Clone {
        fn count(&self) -> foreign::Count;
    }
    pub trait OuterServicePort {
        fn sub(&self) -> impl SubServicePort + '_;
    }
}
impl<S: interface::SubServicePort> interface::OuterServicePort for Outer<S> {
    fn sub(&self) -> impl interface::SubServicePort + '_ {
        self.0.clone()
    }
}
