//! A file scanner can supply its own units and swap instruments at composition.
use instrumentation::{
    Instruments, MeasurementCount, Off, OutcomeName, PointName, count_literal, point_literal,
};
use std::{fs, io, path::Path};

struct FileScanner<I> {
    instruments: I,
}

impl<I: Instruments> FileScanner<I> {
    const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    fn scan(&self, path: &Path) -> io::Result<u64> {
        let start = self.instruments.enter(point_literal(b"scanner.directory"));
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
        self.instruments.leave(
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
}

// This application prints its own observations without a recording backend.
#[derive(Clone, Copy)]
struct PrintCounts;

impl Instruments for PrintCounts {
    type Start = ();

    fn enter(&self, _: PointName) {}

    fn leave(&self, (): (), counts: &[MeasurementCount]) {
        for count in counts {
            let name: &str = count.name.into();
            println!("{name}={}", u64::from(count.value));
        }
    }

    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

fn main() -> io::Result<()> {
    let dir = std::env::args_os().nth(1).unwrap_or_else(|| ".".into());
    let dir = Path::new(&dir);
    let files = if std::env::args_os()
        .nth(2)
        .is_some_and(|arg| arg == "--counts")
    {
        FileScanner::new(PrintCounts).scan(dir)?
    } else {
        FileScanner::new(Off).scan(dir)?
    };
    println!("{files}");
    Ok(())
}
