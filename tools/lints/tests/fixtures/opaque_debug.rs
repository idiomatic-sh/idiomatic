pub struct Service;
pub mod interface {
    pub trait MeasurePort {
        fn value(&self) -> impl core::fmt::Debug;
    }
}
impl interface::MeasurePort for Service {
    fn value(&self) -> impl core::fmt::Debug {
        42_u32
    }
}
