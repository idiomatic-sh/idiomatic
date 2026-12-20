pub struct Service;
pub mod interface {
    pub trait MeasurePort {
        fn values(&self) -> impl Iterator<Item = foreign::Count> + '_;
    }
}
impl interface::MeasurePort for Service {
    fn values(&self) -> impl Iterator<Item = foreign::Count> + '_ {
        (0..1_usize).map(|_| foreign::Count(1))
    }
}
