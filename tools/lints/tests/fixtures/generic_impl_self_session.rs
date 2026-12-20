pub struct Owner<T>(pub core::marker::PhantomData<T>);
pub struct Session<'a, O>(pub &'a O);
pub mod interface {
    pub trait SessionServicePort {
        fn count(&self) -> foreign::Count;
    }
    pub trait OwnerServicePort {
        type Session<'a>: SessionServicePort
        where
            Self: 'a;
    }
}
impl<O> interface::SessionServicePort for Session<'_, O> {
    fn count(&self) -> foreign::Count {
        foreign::Count(1)
    }
}
impl<T> interface::OwnerServicePort for Owner<T> {
    type Session<'a> = Session<'a, Self>
    where
        Self: 'a;
}
