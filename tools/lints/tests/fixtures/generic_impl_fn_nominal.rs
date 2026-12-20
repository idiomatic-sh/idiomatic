pub struct Holder<F>(pub F);
pub mod interface {
    pub trait OuterServicePort {
        type Call: FnOnce(foreign::Count) -> foreign::Name;
        fn call(self) -> Self::Call;
    }
}
impl<F> interface::OuterServicePort for Holder<F>
where
    F: FnOnce(foreign::Count) -> foreign::Name,
{
    type Call = F;
    fn call(self) -> Self::Call {
        self.0
    }
}
