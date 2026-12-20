pub struct Service;
pub mod interface {
    pub trait MeasurePort {
        fn values(&self) -> impl Iterator;
    }
}
impl interface::MeasurePort for Service {
    fn values(&self) -> impl Iterator {
        [1_u32].into_iter()
    }
}
