//! `Rows<R>` implementations and ordered draining for `ProjectFileRows`.

use super::types::{ProjectEntry, ProjectFileRows, ProjectFileRowsState, ProjectRow};
use crate::connection::types::FillerSentence;
use ryo_relations::{FileId, Missing, Relation, ReportText, RowWriter, Rows};

/// Generates `Rows<Row>` for every catalog relation and ordered dispatch for one `ProjectEntry`.
macro_rules! project_rows_impls {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::$module::$row> for ProjectFileRows {
                fn write(&mut self, row: ::ryo_relations::$module::$row) {
                    let state: &mut ProjectFileRowsState = self.as_mut();
                    state.entries.push(ProjectEntry::Row(ProjectRow::$variant(row)));
                }

                fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
                    let state: &mut ProjectFileRowsState = self.as_mut();
                    state.entries.push(ProjectEntry::Partial {
                        relation: Relation::$variant,
                        cause: FillerSentence::from(<&str>::from(report).to_owned()),
                        missing,
                    });
                }

                fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
                    let state: &mut ProjectFileRowsState = self.as_mut();
                    state.entries.push(ProjectEntry::PartialAt {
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

impl ProjectFileRows {
    /// Creates an empty per-file project row buffer.
    #[must_use = "discarding the row buffer drops the project sink"]
    pub fn new() -> Self {
        Self::from(ProjectFileRowsState {
            entries: Vec::new(),
        })
    }

    /// Forwards all buffered typed rows and partial reports to `out` in emission order.
    pub fn drain_into(&mut self, out: &mut impl RowWriter) {
        self.drain_into_writer(out);
    }

    /// Forwards all buffered typed rows and partial reports to any `RowWriter` (including unsized).
    pub(crate) fn drain_into_writer(&mut self, out: &mut (impl RowWriter + ?Sized)) {
        let state: &mut ProjectFileRowsState = self.as_mut();
        for entry in state.entries.drain(..) {
            dispatch_entry(entry, out);
        }
    }
}
