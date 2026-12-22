//! Parse the fixture path and write the scoped results of the reference invocation.
use instrumentation::Off;
use ryo_profiler::{self, profile};
use ryo_replay::{Capture, index_span, verify_snapshot};
use std::{error::Error, ffi::OsString, io::Write, path::Path};

/// Run the historical Ryo instrumentation input on Off and the actual profiling recorder.
fn run(
    mut arguments: impl Iterator<Item = OsString>,
    output: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    let usage = "usage: ryo-profile CASE_DIRECTORY [--self-time OUT.tsv]";
    let directory = arguments.next().ok_or(usage)?;
    let self_time = match arguments.next() {
        None => None,
        Some(flag) if flag == "--self-time" => Some(arguments.next().ok_or(usage)?),
        Some(_) => return Err(usage.into()),
    };
    if arguments.next().is_some() {
        return Err(usage.into());
    }
    let capture = Capture::load(&Capture::manifest(Path::new(&directory)))?;
    let input = index_span::restore(&capture)?;
    index_span::IndexSpan::new(Off).dispatch(&input);
    let measured =
        profile(|recorder| index_span::IndexSpan::new(recorder.clone()).dispatch(&input))?;
    verify_snapshot(&capture, index_span::REFERENCE, &measured.observations)?;
    // This historical input ran on one thread. Reject a different attribution before publishing the report.
    if measured.observations.threads.len() != 1 {
        return Err("the reference profile requires exactly one recording thread".into());
    }
    let current = std::thread::current().id();
    let local = measured
        .observations
        .threads
        .get(&current)
        .ok_or("the fixture produced no observations on its calling thread")?;
    if let Some(path) = self_time {
        let timed = ryo_profiler::profile_exclusive(|kit| {
            index_span::IndexSpan::new(kit.clone()).dispatch(&input);
        })?;
        let mut tsv = Vec::new();
        timed
            .observations
            .write_tsv(&mut tsv, &directory.to_string_lossy(), true)?;
        std::fs::write(path, tsv)?;
    }
    writeln!(
        output,
        "PROFILE\twall_ns={}\tcaller_thread_cpu_ns={}",
        measured.elapsed.wall.as_nanos(),
        measured.elapsed.cpu.as_nanos()
    )?;
    for (point, observation) in &local.points {
        write!(
            output,
            "POINT\t{point}\tthread=caller\tcalls={}",
            observation.calls
        )?;
        for (counter, amount) in &observation.counts {
            write!(output, "\t{counter}={amount}")?;
        }
        writeln!(output)?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    run(std::env::args_os().skip(1), &mut std::io::stdout().lock())
}
