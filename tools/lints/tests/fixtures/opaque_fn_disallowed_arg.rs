pub mod interface {
    pub trait CallablePort {
        fn callback(&self) -> impl FnOnce(u32) -> foreign::Count;
    }
}
