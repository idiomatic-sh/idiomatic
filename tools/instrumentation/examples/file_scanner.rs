//! A file scanner can supply its own units and swap instruments at composition.
use instrumentation::{Instruments, MeasurementCount, Off, count_literal, point_literal};
use std::{fs, io, path::Path};

fn scan(path: &Path, instrument: &impl Instruments) -> io::Result<u64> {
    let start = instrument.enter(point_literal(b"scanner.directory"));
    let mut files = 0;
    let mut skipped = 0;
    let result = (|| {
        for entry in fs::read_dir(path)? {
            if entry?.file_type()?.is_file() {
                files += 1;
            } else {
                skipped += 1;
            }
        }
        Ok(files)
    })();
    instrument.leave(
        start,
        &[
            MeasurementCount {
                name: count_literal(b"files_scanned"),
                value: files.into(),
            },
            MeasurementCount {
                name: count_literal(b"files_skipped"),
                value: skipped.into(),
            },
        ],
    );
    result
}

fn main() -> io::Result<()> {
    let dir = std::env::args_os().nth(1).unwrap_or_else(|| ".".into());
    println!("{}", scan(Path::new(&dir), &Off)?);
    Ok(())
}
