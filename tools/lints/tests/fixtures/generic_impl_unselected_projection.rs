pub struct Outer<I>(pub I);
pub mod interface {
    pub trait OuterServicePort {
        type Start;
    }
}
impl<I: foreign::ForeignNominal> interface::OuterServicePort for Outer<I> {
    type Start = I::Start;
}
