//! `Rows<R>` implementations and ordered draining for `ProjectFileRows`.

use super::types::{ProjectEntry, ProjectFileRows, ProjectRow};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::types::FillerSentence;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::{FileId, Missing, Relation, ReportText, RowWriter, Rows};

/// Generates `Rows<Row>` for every catalog relation and ordered dispatch for one `ProjectEntry`.
macro_rules! project_rows_impls {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::$module::$row> for ProjectFileRows {
                fn write(&mut self, row: ::ryo_relations::$module::$row) {
                    self.entries.push(ProjectEntry::Row(ProjectRow::$variant(row)));
                }

                fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
                    self.entries.push(ProjectEntry::Partial {
                        relation: Relation::$variant,
                        cause: FillerSentence::from(<&str>::from(report).to_owned()),
                        missing,
                    });
                }

                fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
                    self.entries.push(ProjectEntry::PartialAt {
                        relation: Relation::$variant,
                        file,
                        cause: FillerSentence::from(<&str>::from(report).to_owned()),
                        missing,
                    });
                }
            }
        )* )*

        /// Dispatches one buffered `ProjectEntry` to the matching `Rows` impl on `out`.
        fn dispatch_entry(entry: ProjectEntry, out: &mut (impl RowWriter + ?Sized)) {
            match entry {
                ProjectEntry::Row(row) => match row {
                    $( $(
                        ProjectRow::$variant(typed) => {
                            Rows::<::ryo_relations::$module::$row>::write(out, typed);
                        }
                    )* )*
                },
                ProjectEntry::Partial {
                    relation,
                    cause,
                    missing,
                } => match relation {
                    $( $(
                        Relation::$variant => {
                            Rows::<::ryo_relations::$module::$row>::partial(
                                out,
                                ReportText::from(cause.as_ref()),
                                missing,
                            );
                        }
                    )* )*
                },
                ProjectEntry::PartialAt {
                    relation,
                    file,
                    cause,
                    missing,
                } => match relation {
                    $( $(
                        Relation::$variant => {
                            Rows::<::ryo_relations::$module::$row>::partial_at(
                                out,
                                file,
                                ReportText::from(cause.as_ref()),
                                missing,
                            );
                        }
                    )* )*
                },
            }
        }
    };
}

ryo_relations::each_relation!(project_rows_impls);

/// Destination for a project batch after the linked languages agree on its receipt.
pub(crate) struct ProjectDelivery<'a, W: RowWriter + ?Sized, I: Instruments> {
    /// Request's row destination.
    out: &'a mut W,
    /// Worker kit borrowed from the project port.
    instruments: &'a I,
}

impl<'a, W: RowWriter + ?Sized, I: Instruments> ProjectDelivery<'a, W, I> {
    /// Binds a project destination and its observing worker.
    pub(crate) fn new(out: &'a mut W, instruments: &'a I) -> Self {
        Self { out, instruments }
    }

    /// Forwards one validated batch, counting both typed rows and partial reports.
    pub(crate) fn deliver(self, mut rows: ProjectFileRows) {
        if rows.entries.is_empty() {
            return;
        }
        let entries = CountAmount::from(u64::try_from(rows.entries.len()).unwrap_or(u64::MAX));
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ProjectDelivery));
        rows.drain_into_writer(self.out);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: entries,
            }],
        );
    }
}

impl ProjectFileRows {
    /// Creates an empty per-file project row buffer.
    #[must_use = "discarding the row buffer drops the project sink"]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Forwards all buffered typed rows and partial reports to `out` in emission order.
    pub fn drain_into(&mut self, out: &mut impl RowWriter) {
        self.drain_into_writer(out);
    }

    /// Forwards all buffered typed rows and partial reports to any `RowWriter` (including unsized).
    pub(crate) fn drain_into_writer(&mut self, out: &mut (impl RowWriter + ?Sized)) {
        for entry in self.entries.drain(..) {
            dispatch_entry(entry, out);
        }
    }
}

impl ryo_relations::cells::interface::TypedBatch for ProjectFileRows {
    #[inline]
    fn drain(&mut self, out: &mut impl RowWriter) {
        self.drain_into_writer(out);
    }
}
