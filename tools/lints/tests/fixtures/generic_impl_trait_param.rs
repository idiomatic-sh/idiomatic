pub struct Sink;
pub mod interface {
    pub trait RowsServicePort<Row> {
        fn write(&mut self, row: Row);
    }
}
impl<Row> interface::RowsServicePort<Row> for Sink {
    fn write(&mut self, _row: Row) {}
}
