pub struct Outer<S>(pub S);
pub mod interface {
    pub trait SubServicePort {
        type Kit: foreign::ForeignNominal;
        fn kit(&self) -> &Self::Kit;
    }
    pub trait OuterServicePort {
        type Kit: foreign::ForeignNominal;
        fn kit(&self) -> &Self::Kit;
    }
}
impl<S: interface::SubServicePort> interface::OuterServicePort for Outer<S> {
    type Kit = S::Kit;
    fn kit(&self) -> &Self::Kit {
        self.0.kit()
    }
}
