pub mod interface {
    pub trait MeasurePort {
        fn values(&self) -> impl IntoIterator<Item = foreign::Count>;
    }
}
