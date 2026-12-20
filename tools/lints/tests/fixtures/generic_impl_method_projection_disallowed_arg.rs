pub trait ItemCarrier<T> {
    type Row;
}
pub struct Service;
pub mod interface {
    pub trait CodecPort {
        fn encode<R: super::ItemCarrier<u32>>(&self, row: <R as super::ItemCarrier<u32>>::Row) -> foreign::Count;
    }
}
impl interface::CodecPort for Service {
    fn encode<R: ItemCarrier<u32>>(&self, _row: <R as ItemCarrier<u32>>::Row) -> foreign::Count {
        foreign::Count(1)
    }
}
