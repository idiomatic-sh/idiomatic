//! On-disk `cache` port adapter persisting findings atomically in `findings.bin`.
use super::types::{ExistingStoreDecode, RawReadOutcome, ReadStoreResult, WriteOutcome};
use super::{schemas, writer};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BuildIdentity, BuildIdentityLookup, CacheCount, CacheDirectory, CacheLocation, CacheOutcome,
    CachePersistence, CachePoint, Kept, RecordBytes,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};

/// File-backed [`CacheOutboundPort`] adapter storing findings under `findings.bin`.
#[derive(Debug)]
pub(super) struct CacheFileAdapter<I> {
    /// Directory containing `findings.bin`.
    directory: CacheDirectory,
    /// Build identity resolved once at construction time.
    build: Result<BuildIdentity, CacheError>,
    /// Injected measurement kit.
    instruments: I,
}

impl<I> CacheFileAdapter<I> {
    /// Builds a file-backed cache adapter, resolving its build identity once.
    #[must_use = "use the constructed file cache adapter as a CacheOutboundPort"]
    pub(super) fn new(location: CacheLocation, instruments: I) -> Self {
        let build = writer::resolve_build(&location.build);
        Self {
            directory: location.directory,
            build,
            instruments,
        }
    }
}

impl<I: Instruments> CacheFileAdapter<I> {
    /// Reads and decodes `findings.bin` inside `self.directory` under `build`.
    fn read_store(&self, build: &BuildIdentity) -> Result<ReadStoreResult, CacheError> {
        writer::validate_directory_readable(&self.directory)?;
        let io_start = self.instruments.enter(PointName::from(CachePoint::ReadIo));
        let raw_result = writer::read_raw_file(&self.directory);
        self.instruments.leave(io_start, &[]);
        let raw_bytes = match raw_result {
            RawReadOutcome::Found(bytes) => bytes,
            RawReadOutcome::Missing => {
                return Ok(ReadStoreResult {
                    kept: Kept::default(),
                    outcome: CacheOutcome::Empty,
                });
            }
            RawReadOutcome::Unreadable => {
                return Ok(ReadStoreResult {
                    kept: Kept::default(),
                    outcome: CacheOutcome::Unreadable,
                });
            }
        };
        let decode_start = self
            .instruments
            .enter(PointName::from(CachePoint::ReadDecode));
        let decoded = schemas::decode_file_bytes(RecordBytes(raw_bytes.as_ref()), build);
        self.instruments.leave(decode_start, &[]);
        match decoded {
            Ok(kept) => {
                let outcome = if kept.scopes.is_empty() {
                    CacheOutcome::Empty
                } else {
                    CacheOutcome::Loaded
                };
                Ok(ReadStoreResult { kept, outcome })
            }
            Err(_) => Ok(ReadStoreResult {
                kept: Kept::default(),
                outcome: CacheOutcome::Corrupt,
            }),
        }
    }

    /// Merges `updates` into any valid on-disk snapshot under an exclusive advisory lock and
    /// atomically replaces `findings.bin`.
    fn write_store(
        &self,
        build: &BuildIdentity,
        updates: &Kept,
    ) -> Result<WriteOutcome, CacheError> {
        writer::ensure_cache_dir(&self.directory)?;
        let _lock = writer::acquire_write_lock(&self.directory)?;
        let existing_raw = writer::read_existing_bytes(&self.directory)?;
        let mut merged = match existing_raw.as_ref() {
            Some(bytes) => match schemas::decode_existing_store(RecordBytes(bytes.as_ref()), build)
            {
                ExistingStoreDecode::Valid(kept) => kept,
                ExistingStoreDecode::OtherBuild => Kept::default(),
                ExistingStoreDecode::Corrupt(reason) => {
                    return Err(CacheError::Unwritable {
                        directory: self.directory.clone(),
                        reason,
                    });
                }
            },
            None => Kept::default(),
        };
        writer::merge_kept(&mut merged, updates);

        let encode_start = self
            .instruments
            .enter(PointName::from(CachePoint::KeepEncode));
        let encoded = schemas::encode_file_bytes(build, &merged);
        self.instruments.leave(encode_start, &[]);

        if existing_raw.as_ref().map(AsRef::as_ref) == Some(encoded.as_ref()) {
            return Ok(WriteOutcome::Unchanged);
        }

        let io_start = self.instruments.enter(PointName::from(CachePoint::KeepIo));
        let write_result = writer::persist_atomic(&self.directory, RecordBytes(encoded.as_ref()));
        self.instruments.leave(io_start, &[]);
        write_result?;
        Ok(WriteOutcome::Written)
    }
}

impl<I: Instruments> CacheOutboundPort for CacheFileAdapter<I> {
    fn persistence(&self) -> CachePersistence {
        CachePersistence::Active
    }

    fn read(&self) -> Result<Kept, CacheError> {
        let point = PointName::from(CachePoint::Read);
        let start = self.instruments.enter(point);
        let build = match &self.build {
            Ok(identity) => identity,
            Err(err) => {
                self.instruments
                    .outcome(point, OutcomeName::from(CacheOutcome::Refused));
                self.instruments.leave(start, &[]);
                return Err(err.clone());
            }
        };
        match self.read_store(build) {
            Ok(ReadStoreResult { kept, outcome }) => {
                self.instruments.outcome(point, OutcomeName::from(outcome));
                let counts = [MeasurementCount {
                    name: CountName::from(CacheCount::Scopes),
                    value: CountAmount::from(u64::try_from(kept.scopes.len()).unwrap_or(u64::MAX)),
                }];
                self.instruments.leave(start, &counts);
                Ok(kept)
            }
            Err(err) => {
                self.instruments
                    .outcome(point, OutcomeName::from(CacheOutcome::Refused));
                self.instruments.leave(start, &[]);
                Err(err)
            }
        }
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        let point = PointName::from(CachePoint::Keep);
        let start = self.instruments.enter(point);
        let build = match &self.build {
            Ok(identity) => identity,
            Err(err) => {
                self.instruments
                    .outcome(point, OutcomeName::from(CacheOutcome::Refused));
                self.instruments.leave(start, &[]);
                return Err(err.clone());
            }
        };
        let result = self.write_store(build, updates);
        match &result {
            Ok(WriteOutcome::Written) => {
                self.instruments
                    .outcome(point, OutcomeName::from(CacheOutcome::Written));
                let counts = [MeasurementCount {
                    name: CountName::from(CacheCount::Scopes),
                    value: CountAmount::from(
                        u64::try_from(updates.scopes.len()).unwrap_or(u64::MAX),
                    ),
                }];
                self.instruments.leave(start, &counts);
                Ok(())
            }
            Ok(WriteOutcome::Unchanged) => {
                self.instruments
                    .outcome(point, OutcomeName::from(CacheOutcome::Unchanged));
                let counts = [MeasurementCount {
                    name: CountName::from(CacheCount::Scopes),
                    value: CountAmount::from(
                        u64::try_from(updates.scopes.len()).unwrap_or(u64::MAX),
                    ),
                }];
                self.instruments.leave(start, &counts);
                Ok(())
            }
            Err(err) => {
                self.instruments
                    .outcome(point, OutcomeName::from(CacheOutcome::Refused));
                self.instruments.leave(start, &[]);
                Err(err.clone())
            }
        }
    }

    fn build_identity(&self) -> Result<BuildIdentityLookup, CacheError> {
        self.build.clone().map(BuildIdentityLookup::Present)
    }
}
