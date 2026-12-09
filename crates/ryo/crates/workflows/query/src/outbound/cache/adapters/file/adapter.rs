//! On-disk `cache` port adapter persisting findings atomically in `.ryo_cache/findings.bin`.

use super::types::WriteOutcome;
use super::writer::{read_file_store, resolve_build, write_file_store};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CachePort;
use crate::outbound::cache::types::{
    BuildIdentity, CacheCount, CacheDirectory, CacheLocation, CacheOutcome, CachePoint, Kept,
};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};

/// File-backed [`CachePort`] adapter storing findings under `.ryo_cache/findings.bin`.
#[derive(Debug)]
pub(crate) struct CacheFileAdapter<I> {
    /// Root directory containing `.ryo_cache/findings.bin`.
    directory: CacheDirectory,
    /// Build identity resolved once at construction time.
    build: Result<BuildIdentity, CacheError>,
    /// Injected measurement kit.
    instruments: I,
}

impl<I> CacheFileAdapter<I> {
    /// Builds a file-backed cache adapter, resolving its build identity once.
    #[must_use = "use the constructed file cache adapter as a CachePort"]
    pub(crate) fn new(location: CacheLocation, instruments: I) -> Self {
        let build = resolve_build(&location.build);
        Self {
            directory: location.directory,
            build,
            instruments,
        }
    }
}

impl<I: Instruments> CachePort for CacheFileAdapter<I> {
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
        let result = read_file_store(&self.directory, build, &self.instruments);
        if let Ok(kept) = &result {
            let outcome = if kept.scopes.is_empty() {
                CacheOutcome::Empty
            } else {
                CacheOutcome::Loaded
            };
            self.instruments.outcome(point, OutcomeName::from(outcome));
            let counts = [MeasurementCount {
                name: CountName::from(CacheCount::Scopes),
                value: CountAmount::from(u64::try_from(kept.scopes.len()).unwrap_or(u64::MAX)),
            }];
            self.instruments.leave(start, &counts);
        } else {
            self.instruments
                .outcome(point, OutcomeName::from(CacheOutcome::Refused));
            self.instruments.leave(start, &[]);
        }
        result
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
        let result = write_file_store(&self.directory, build, updates, &self.instruments);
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
}
