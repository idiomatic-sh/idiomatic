//! Typed `RowWriter` collector staging emitted rows and partials without naming `Relation::*`.

use crate::scan::errors::PartialCause;
use ryo_relations::{FileId, Missing, Relation, RelationsItem, ReportText, Rows};

/// Uninterpreted 64-bit payload staged from `RowWriter` before translation to store cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawWord(pub u64);

/// Buffered raw row emitted by `RowWriter` during closed or precollected project reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StagedRow {
    /// Target catalog relation.
    pub relation: Relation,
    /// Raw 64-bit cell payloads translated before reaching store writers.
    pub words: Box<[RawWord]>,
}

/// Raw partial report buffered by [`ProjectRowCollector`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StagedPartial {
    /// Target catalog relation.
    pub relation: Relation,
    /// File ordinal (`None` for repository scope).
    pub file: Option<FileId>,
    /// Explanatory sentence.
    pub cause: PartialCause,
    /// Missing scope.
    pub missing: Missing,
}

/// Implements `RowWriter` across all catalog relations via `each_relation!` and `RelationsItem`.
#[derive(Default, Debug)]
pub(crate) struct ProjectRowCollector {
    /// Emitted rows in call order.
    pub rows: Vec<StagedRow>,
    /// Emitted partial reports in call order.
    pub partials: Vec<StagedPartial>,
}

impl ProjectRowCollector {
    /// Records one typed relation row via its [`RelationsItem`] trait methods.
    fn record_row<R>(&mut self, row: R::Row)
    where
        R: RelationsItem,
        ryo_relations::CatalogMembership: From<[R; 0]>,
    {
        let relation = R::relation();
        let raw = R::words(row);
        let words: Box<[RawWord]> = raw
            .as_ref()
            .iter()
            .map(|&word| RawWord(u64::from(word)))
            .collect();
        self.rows.push(StagedRow { relation, words });
    }

    /// Records a repository-scoped partial report.
    fn record_partial<R>(&mut self, report: ReportText<'_>, missing: Missing)
    where
        R: RelationsItem,
        ryo_relations::CatalogMembership: From<[R; 0]>,
    {
        self.partials.push(StagedPartial {
            relation: R::relation(),
            file: None,
            cause: PartialCause::from(<&str>::from(report).to_owned()),
            missing,
        });
    }

    /// Records a file-scoped partial report.
    fn record_partial_at<R>(&mut self, file: FileId, report: ReportText<'_>, missing: Missing)
    where
        R: RelationsItem,
        ryo_relations::CatalogMembership: From<[R; 0]>,
    {
        self.partials.push(StagedPartial {
            relation: R::relation(),
            file: Some(file),
            cause: PartialCause::from(<&str>::from(report).to_owned()),
            missing,
        });
    }
}

/// Expands `Rows<Row>` for every catalog relation using `RelationsItem`.
macro_rules! impl_collector_rows {
    ( $( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::$module::$row> for ProjectRowCollector {
                fn write(&mut self, row: ::ryo_relations::$module::$row) {
                    self.record_row::<::ryo_relations::$module::$item>(row);
                }

                fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
                    self.record_partial::<::ryo_relations::$module::$item>(report, missing);
                }

                fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
                    self.record_partial_at::<::ryo_relations::$module::$item>(file, report, missing);
                }
            }
        )* )*
    };
}

ryo_relations::each_relation!(impl_collector_rows);
