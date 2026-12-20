pub struct Service;
pub mod interface {
    pub trait CallablePort {
        fn callback(&self) -> impl FnOnce(foreign::Count) -> foreign::Name + '_;
    }
}
impl interface::CallablePort for Service {
    fn callback(&self) -> impl FnOnce(foreign::Count) -> foreign::Name + '_ {
        |count| foreign::Name(count.0.to_string())
    }
}
