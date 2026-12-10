//! Borrowed cell checks for relation encoders.
/// The item tests compare the encoder's borrowed row during `TableWrite::row` (`syntax_child/item_test.rs`).
struct ExpectedRow<'a> {
    /// The case supplies an independent expectation in catalog column order.
    expected: &'a [ryo_table::CellWord],
    /// A missing or duplicate write fails the case.
    writes: usize,
}

impl ryo_table::TableWrite for ExpectedRow<'_> {
    type Table = usize;

    fn row(&mut self, cells: &[ryo_table::CellWord]) {
        assert_eq!(cells, self.expected);
        self.writes += 1;
    }

    fn column(&mut self, _: Vec<ryo_table::CellWord>) {
        panic!("expected a row")
    }

    fn gather(
        &mut self,
        _: &impl ryo_table::TableColumns,
        _: &[ryo_table::RowNumber],
        _: &[ryo_table::ColumnNumber],
    ) {
        panic!("expected a row")
    }

    fn append(&mut self, _: &impl ryo_table::TableColumns) {
        panic!("expected a row")
    }

    fn finish(self) -> usize {
        self.writes
    }
}

pub(crate) fn words(actual: &[ryo_table::CellWord], expected: &[ryo_table::CellWord]) {
    use ryo_table::TableWrite as _;
    let mut writer = ExpectedRow {
        expected,
        writes: 0,
    };
    writer.row(actual);
    assert_eq!(writer.finish(), 1);
}
