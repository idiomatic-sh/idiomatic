pub mod interface {
    pub trait MeasurePort {
        fn values(&self) -> impl Iterator<Item = foreign::Count> + AsRef<str>;
    }
}
