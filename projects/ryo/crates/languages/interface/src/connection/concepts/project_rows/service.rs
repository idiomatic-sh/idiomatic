//! `Rows<R>` implementations and ordered draining for `ProjectFileRows`.
use super::types::{ProjectEntry, ProjectFileRows, ProjectRow, ProjectRun};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::types::FillerSentence;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::form::interface::TypedBatch;
use ryo_relations::rows::interface::{RowWriter, RowsServicePort as Rows};
use ryo_relations::row_writer::types::{Missing, ReportText};

/// Generates `Rows<Row>` for every catalog relation and ordered dispatch for one `ProjectEntry`.
macro_rules! project_rows_impls {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::catalog::schema::$row> for ProjectFileRows {
                fn write(&mut self, row: ::ryo_relations::catalog::schema::$row) {
                    // Keep a homogeneous batch at the relation's native width. Once
                    // mixed, use inline entries so alternating relations never cause
                    // a separate allocation for each run.
                    if let [only] = self.entries.as_mut_slice() {
                        match only {
                            ProjectEntry::Run(ProjectRun::$variant(rows)) => {
                                rows.push(row);
                                return;
                            }
                            ProjectEntry::Row(ProjectRow::$variant(first)) => {
                                *only = ProjectEntry::Run(ProjectRun::$variant(vec![*first, row]));
                                return;
                            }
                            _ => {}
                        }
                    }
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

        /// Only the leading entry can hold multiple rows. Count the rest individually.
        fn emission_count(entries: &[ProjectEntry]) -> usize {
            match entries {
                [ProjectEntry::Run(run), rest @ ..] => rest.len() + match run {
                    $( $( ProjectRun::$variant(rows) => rows.len(), )* )*
                },
                _ => entries.len(),
            }
        }

        /// Dispatches one buffered `ProjectEntry` to the matching `Rows` impl on `out`.
        fn dispatch_entry(entry: ProjectEntry, out: &mut impl RowWriter) {
            match entry {
                ProjectEntry::Row(row) => match row {
                    $( $(
                        ProjectRow::$variant(typed) => {
                            Rows::<::ryo_relations::catalog::schema::$row>::write(out, typed);
                        }
                    )* )*
                },
                ProjectEntry::Run(run) => match run {
                    $( $(
                        ProjectRun::$variant(rows) => {
                            for row in rows {
                                Rows::<::ryo_relations::catalog::schema::$row>::write(out, row);
                            }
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
                            Rows::<::ryo_relations::catalog::schema::$row>::partial(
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
                            Rows::<::ryo_relations::catalog::schema::$row>::partial_at(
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
pub(crate) struct ProjectDelivery<'a, I: Instruments> {
    /// Request's row destination.
    out: &'a mut ProjectFileRows,
    /// Worker kit borrowed from the project port.
    instruments: &'a I,
}

impl<'a, I: Instruments> ProjectDelivery<'a, I> {
    /// Binds a project destination and its observing worker.
    pub(crate) fn new(out: &'a mut ProjectFileRows, instruments: &'a I) -> Self {
        Self { out, instruments }
    }

    /// Forwards one validated batch, counting both typed rows and partial reports.
    pub(crate) fn deliver(self, mut rows: ProjectFileRows) {
        if rows.entries.is_empty() {
            return;
        }
        let entries =
            CountAmount::from(u64::try_from(emission_count(&rows.entries)).unwrap_or(u64::MAX));
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ProjectDelivery));
        if self.out.entries.is_empty() && self.out.entries.capacity() < rows.entries.len() {
            self.out.entries = rows.entries;
        } else if self.out.entries.is_empty() {
            self.out.entries.append(&mut rows.entries);
        } else {
            rows.drain_into(self.out);
        }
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
        for entry in self.entries.drain(..) {
            dispatch_entry(entry, out);
        }
    }
}

impl TypedBatch for ProjectFileRows {
    #[inline]
    fn drain(&mut self, out: &mut impl RowWriter) {
        self.drain_into(out);
    }
}
