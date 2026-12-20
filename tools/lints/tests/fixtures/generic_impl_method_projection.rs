pub trait ItemCarrier {
    type Row;
}
pub struct Service;
pub mod interface {
    pub trait CodecPort {
        fn encode<R: super::ItemCarrier>(&self, row: R::Row) -> R::Row;
    }
}
impl interface::CodecPort for Service {
    fn encode<R: ItemCarrier>(&self, row: R::Row) -> R::Row {
        row
    }
}
