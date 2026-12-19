//! `Rows<R>` implementations and ordered draining for `ProjectFileRows`.
use super::interface::ProjectRowsServicePort;
use super::schema::{ProjectRow, ProjectRun};
use super::types::{Delivery, ProjectEntry, ProjectFileRows};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::types::FillerSentence;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowWriter;
use ryo_relations::rows::interface::RowsServicePort as Rows;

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
pub(super) struct ProjectRowsService<I> {
    /// Recorder selected by the caller.
    instruments: I,
}

impl<I: Instruments> ProjectRowsService<I> {
    /// Retain the recorder for all calls.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ProjectRowsServicePort for ProjectRowsService<I> {
    /// Forwards one validated batch, counting both typed rows and partial reports.
    fn deliver(&self, mut rows: ProjectFileRows, destination: &mut ProjectFileRows) {
        if rows.entries.is_empty() {
            return;
        }
        let entries =
            CountAmount::from(u64::try_from(emission_count(&rows.entries)).unwrap_or(u64::MAX));
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ProjectDelivery));
        if destination.entries.is_empty() && destination.entries.capacity() < rows.entries.len() {
            destination.entries = rows.entries;
        } else if destination.entries.is_empty() {
            destination.entries.append(&mut rows.entries);
        } else {
            for entry in rows.entries {
                dispatch_entry(entry, destination);
            }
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

/// Destination chosen before draining a buffered project.
impl<W: RowWriter> From<(&mut ProjectFileRows, &mut W)> for Delivery {
    fn from((batch, writer): (&mut ProjectFileRows, &mut W)) -> Self {
        for entry in batch.entries.drain(..) {
            dispatch_entry(entry, writer);
        }
        Self
    }
}
