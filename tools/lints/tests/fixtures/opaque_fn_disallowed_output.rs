pub mod interface {
    pub trait CallablePort {
        fn callback(&self) -> impl FnOnce(foreign::Count) -> Vec<u8>;
    }
}
