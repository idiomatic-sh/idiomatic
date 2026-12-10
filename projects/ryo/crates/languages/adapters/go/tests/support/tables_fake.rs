//! Pooled `TableFill` and `Rows` test doubles owned by integration tests.

use ryo_language::{
    CellWord, FileId, Missing, Relation, RelationsItem, ReportText, Rows, TableFill,
};
use std::collections::BTreeMap;

/// Columnar sink implementing `TableFill` with buffer reuse across files.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Columns pushed by the most recent fill in column order.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Reusable column buffers handed back through `take`.
    pub(crate) pool: Vec<Vec<CellWord>>,
    /// Number of `column()` calls recorded.
    pub(crate) column_calls: usize,
}

impl ColumnSink {
    /// Clears emitted columns while retaining their heap buffers in the pool for reuse.
    pub(crate) fn recycle(&mut self) {
        self.column_calls = 0;
        for mut col in self.columns.drain(..).rev() {
            col.clear();
            self.pool.push(col);
        }
    }
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.pool.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.column_calls += 1;
        self.columns.push(cells);
    }
}

/// In-memory `Rows` collector used for manifest/project reads.
#[derive(Debug, Default)]
pub(crate) struct Collect {
    /// Emitted rows keyed by `Relation` (stored as raw u64 words).
    pub(crate) rows: BTreeMap<Relation, Vec<Vec<u64>>>,
    /// Partial causes keyed by `Relation`.
    pub(crate) partials: BTreeMap<Relation, Vec<String>>,
}

/// Generates `Rows<R::Row>` for every catalog relation on `Collect`.
macro_rules! impl_collect_rows {
    (
        syntax { $( $sv:ident $sm:ident $sr:ident $sc:ident ; )* }
        manifest { $( $mv:ident $mm:ident $mr:ident $mc:ident ; )* }
        engine { $( $ev:ident $em:ident $er:ident $ec:ident ; )* }
    ) => {
        $( impl_collect_rows!(@one $sv $sm $sr); )*
        $( impl_collect_rows!(@one $mv $mm $mr); )*
        $( impl_collect_rows!(@one $ev $em $er); )*
    };
    (@one $variant:ident $module:ident $row:ident) => {
        impl Rows<ryo_language::$row> for Collect {
            fn write(&mut self, row: ryo_language::$row) {
                let words = <ryo_language::$variant as RelationsItem>::words(row);
                self.rows
                    .entry(Relation::$variant)
                    .or_default()
                    .push(words.as_ref().iter().copied().map(u64::from).collect());
            }

            fn partial(&mut self, cause: ReportText<'_>, _missing: Missing) {
                self.partials
                    .entry(Relation::$variant)
                    .or_default()
                    .push(<&str>::from(cause).to_owned());
            }

            fn partial_at(&mut self, _file: FileId, cause: ReportText<'_>, _missing: Missing) {
                self.partials
                    .entry(Relation::$variant)
                    .or_default()
                    .push(<&str>::from(cause).to_owned());
            }
        }
    };
}

ryo_language::each_relation!(impl_collect_rows);
