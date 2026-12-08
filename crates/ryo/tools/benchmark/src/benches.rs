//! Compare the original registered Divan workloads at matched stack locations.
use crate::sample;
use std::{
    fs::{self, File},
    io::{self, Read as _},
    path::PathBuf,
};

pub mod comparison;
pub mod worker;

/// Make an exclusive directory for the raw native tables and workload schedules.
///
/// # Errors
/// Returns a filesystem error if the random source or fresh directory is unavailable.
pub fn receipt_directory() -> io::Result<PathBuf> {
    let mut salt = [0_u8; 8];
    File::open("/dev/urandom")?.read_exact(&mut salt)?;
    let directory =
        std::env::temp_dir().join(format!("ryo-growth-{:016x}", u64::from_le_bytes(salt)));
    fs::DirBuilder::new().create(&directory)?;
    Ok(directory)
}
