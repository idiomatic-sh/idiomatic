//! Parse the fixture path and write the scoped results of the reference invocation.
use instrumentation::Off;
use ryo_profiler::profile;
use ryo_replay::{Capture, index_span, verify_snapshot};
use std::{error::Error, ffi::OsString, io::Write, path::Path};

/// Run the historical Ryo instrumentation input on Off and the actual profiling recorder.
fn run(
    mut arguments: impl Iterator<Item = OsString>,
    output: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    let usage = "usage: ryo-profile CASE_DIRECTORY";
    let directory = arguments.next().ok_or(usage)?;
    if arguments.next().is_some() {
        return Err(usage.into());
    }
    let capture = Capture::load(&Capture::manifest(Path::new(&directory)))?;
    let input = index_span::restore(&capture)?;
    index_span::dispatch(&input, &Off);
    let measured = profile(|kit| index_span::dispatch(&input, kit))?;
    verify_snapshot(&capture, index_span::REFERENCE, &measured.observations)?;
    writeln!(
        output,
        "PROFILE\twall_ns={}\tcaller_thread_cpu_ns={}",
        measured.elapsed.wall.as_nanos(),
        measured.elapsed.cpu.as_nanos()
    )?;
    let current = std::thread::current().id();
    let local = measured
        .observations
        .threads
        .get(&current)
        .ok_or("the fixture produced no observations on its calling thread")?;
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(std::env::args_os().skip(1), &mut std::io::stdout().lock())
}
