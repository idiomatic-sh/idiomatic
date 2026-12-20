pub struct Holder<F>(pub F);
pub mod interface {
    pub trait OuterServicePort {
        type Call;
        fn call(self) -> Self::Call;
    }
}
impl<F, R> interface::OuterServicePort for Holder<F>
where
    F: FnOnce(foreign::Count) -> R,
{
    type Call = F;
    fn call(self) -> Self::Call {
        self.0
    }
}
