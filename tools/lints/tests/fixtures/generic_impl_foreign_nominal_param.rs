pub struct Outer<I>(pub I);
pub mod interface {
    pub trait OuterServicePort {
        type Kit: foreign::ForeignNominal;
        fn kit(&self) -> &Self::Kit;
    }
}
impl<I: foreign::ForeignNominal> interface::OuterServicePort for Outer<I> {
    type Kit = I;
    fn kit(&self) -> &Self::Kit {
        &self.0
    }
}
