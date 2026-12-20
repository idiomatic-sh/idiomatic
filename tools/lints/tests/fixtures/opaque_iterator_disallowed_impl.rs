pub struct Service;
pub mod interface {
    pub trait MeasurePort {
        fn values(&self) -> impl Iterator<Item = Vec<u8>>;
    }
}
impl interface::MeasurePort for Service {
    fn values(&self) -> impl Iterator<Item = Vec<u8>> {
        core::iter::empty()
    }
}
