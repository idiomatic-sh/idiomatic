//! `check` withdraws the previous postcard file before measuring and publishes its replacement last.
#[cfg(unix)]
use super::constants::ORDINARY_MODE;
use super::constants::{DIAGNOSTICS, FILE, GITIGNORE, GITIGNORE_TEXT, TAG, TAG_TEXT};
use super::schemas::{diagnostic_artifact, read, write};
use super::settings::CheckStorePostcardSettings;
use crate::outbound::check_store::errors::CheckStoreError;
use crate::outbound::check_store::interface::CheckStorePort;
use crate::outbound::check_store::types::{Store, Stored};
use std::io::Write as _;

/// A temporary file that, renamed into place, is readable as any file `std::fs::write` makes: its mode is
/// `ORDINARY_MODE` less the umask, not the private `0o600` a temporary file starts with.
#[cfg(unix)]
fn ordinary() -> tempfile::Builder<'static, 'static> {
    let mut builder = tempfile::Builder::new();
    let _: &mut tempfile::Builder<'_, '_> = builder.permissions(
        <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(ORDINARY_MODE),
    );
    builder
}

/// A temporary file as any is made where files have no mode.
#[cfg(not(unix))]
fn ordinary() -> tempfile::Builder<'static, 'static> {
    tempfile::Builder::new()
}

/// The store adapter: it owns its file.
#[derive(Debug)]
pub(crate) struct CheckStorePostcardAdapter {
    /// Its directory and the build that runs.
    pub settings: CheckStorePostcardSettings,
}

impl CheckStorePostcardAdapter {
    /// Report failures from both withdrawal and publication against the same cache directory.
    fn failure(&self, error: impl std::fmt::Display) -> CheckStoreError {
        CheckStoreError::Unwritable {
            directory: self.settings.directory.display().to_string(),
            reason: error.to_string(),
        }
    }

    /// Remove the directory entry without opening the old file for writing or following links.
    fn invalidate(&self) -> Result<(), CheckStoreError> {
        match std::fs::remove_file(self.settings.directory.join(FILE)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(self.failure(error)),
        }
    }

    /// Bind the adapter to the product's cache directory and build.
    pub(crate) fn new(store: Store) -> Self {
        Self {
            settings: CheckStorePostcardSettings {
                directory: store.directory,
                build: store.build,
            },
        }
    }
}

impl CheckStorePort for CheckStorePostcardAdapter {
    fn load(&self) -> Stored {
        std::fs::read(self.settings.directory.join(FILE))
            .ok() // tastemaker-ignore[idiomatic.arch/no-ok-on-result]: a store that cannot be read is no store: the run finds nothing kept and writes it anew
            .map_or_else(Stored::default, |bytes| {
                // Bytes that are no store of this build are a cold miss whatever the reason: the run writes the store anew.
                read(&bytes, &self.settings.build).unwrap_or_default()
            })
    }

    fn take(&self) -> Result<Stored, CheckStoreError> {
        let previous = self.load();
        self.invalidate()?;
        Ok(previous)
    }

    fn keep(&self, stored: &Stored) -> Result<(), CheckStoreError> {
        // Another check may have published since take(). Withdraw that report before any fallible writes.
        self.invalidate()?;
        let directory = &self.settings.directory;
        std::fs::create_dir_all(directory).map_err(|error| self.failure(error))?;
        for (name, text) in [(TAG, TAG_TEXT), (GITIGNORE, GITIGNORE_TEXT)] {
            // Written once: a file that is there already is kept as it is.
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(directory.join(name))
            {
                Ok(mut created) => created
                    .write_all(text.as_bytes())
                    .map_err(|error| self.failure(error))?,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(self.failure(error)),
            }
        }
        let bytes = write(stored, &self.settings.build).map_err(|error| self.failure(error))?;
        let diagnostics = diagnostic_artifact(stored, &self.settings.build, &bytes)
            .map_err(|error| self.failure(error))?;
        let mut artifact = ordinary()
            .tempfile_in(directory)
            .map_err(|error| self.failure(error))?;
        artifact
            .write_all(&diagnostics)
            .map_err(|error| self.failure(error))?;
        let mut writing = ordinary()
            .tempfile_in(directory)
            .map_err(|error| self.failure(error))?;
        writing
            .write_all(&bytes)
            .map_err(|error| self.failure(error))?;
        // Only the final rename authorizes ratchet changes.
        drop(
            artifact
                .persist(directory.join(DIAGNOSTICS))
                .map_err(|error| self.failure(error))?,
        );
        drop(
            writing
                .persist(directory.join(FILE))
                .map_err(|error| self.failure(error))?,
        );
        Ok(())
    }
}
