//! Batch structural query use-case implementation.

use super::errors::QueryError;
use super::interface::QueryUseCase;
use super::types::{
    FileFindings, FileIndex, ProfileRecording, QueryPoint, QueryReport, QueryRequest,
    RecordedProfile,
};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_engine::execute::interface::ExecuteServicePort;
use ryo_engine::execute::types::FileInput;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;

/// Orchestrate sequential quiet or profiled batch execution over an injected `ExecuteServicePort`.
#[derive(Debug)]
pub(super) struct QueryUseCaseImpl<E: ExecuteServicePort, I: Instruments> {
    /// Zero-copy per-file execution engine bound to one compiled program.
    engine: E,
    /// Instrumentation recorder selected at composition.
    instruments: I,
}

impl<E: ExecuteServicePort, I: Instruments> QueryUseCaseImpl<E, I> {
    /// Bind the execution engine and instrumentation recorder.
    pub(super) const fn new(engine: E, instruments: I) -> Self {
        Self {
            engine,
            instruments,
        }
    }
}

impl<E: ExecuteServicePort, I: Instruments> QueryUseCase for QueryUseCaseImpl<E, I> {
    fn query(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        let start = self.instruments.enter(PointName::from(QueryPoint::Run));
        let rows_in = u64::try_from(request.files.len()).unwrap_or(u64::MAX);
        let verdict = self.execute_batch(request);
        let rows_out = match &verdict {
            Ok(report) => u64::try_from(report.files.len()).unwrap_or(u64::MAX),
            Err(_) => 0,
        };
        let counts = [
            MeasurementCount {
                name: CountName::from("rows_in"),
                value: CountAmount::from(rows_in),
            },
            MeasurementCount {
                name: CountName::from("rows_out"),
                value: CountAmount::from(rows_out),
            },
        ];
        self.instruments.leave(start, &counts);
        verdict
    }
}

impl<E: ExecuteServicePort, I: Instruments> QueryUseCaseImpl<E, I> {
    /// Run the batch request sequentially over `self.engine`.
    fn execute_batch(&mut self, request: QueryRequest) -> Result<QueryReport, QueryError> {
        if request.files.is_empty() {
            return Err(QueryError::EmptyFiles);
        }
        let mut files = Vec::new();
        match request.recording {
            ProfileRecording::Off => {
                for (index, file) in request.files.iter().enumerate() {
                    let input = FileInput {
                        path: NameText::from(file.path.0.as_str()),
                        source: ByteSlice::from(file.source.0.as_slice()),
                    };
                    match self.engine.execute(input) {
                        Ok(found) if !found.hits.is_empty() => files.push(FileFindings {
                            file_index: FileIndex(index),
                            hits: found.hits,
                        }),
                        Ok(_) | Err(WalkError::Rejected) => {}
                        Err(err) => return Err(QueryError::Walk(err)),
                    }
                }
                Ok(QueryReport {
                    files,
                    profile: RecordedProfile::Off,
                })
            }
            ProfileRecording::On => {
                let mut profile = self.engine.new_profile();
                for (index, file) in request.files.iter().enumerate() {
                    let input = FileInput {
                        path: NameText::from(file.path.0.as_str()),
                        source: ByteSlice::from(file.source.0.as_slice()),
                    };
                    match self.engine.execute_profiled(input, &mut profile) {
                        Ok(found) if !found.hits.is_empty() => files.push(FileFindings {
                            file_index: FileIndex(index),
                            hits: found.hits,
                        }),
                        Ok(_) | Err(WalkError::Rejected) => {}
                        Err(err) => return Err(QueryError::Walk(err)),
                    }
                }
                Ok(QueryReport {
                    files,
                    profile: RecordedProfile::Recorded(Box::new(profile)),
                })
            }
        }
    }
}
