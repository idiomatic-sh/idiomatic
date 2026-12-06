//! Exercise the benchmark-owned listing with local collaborators.
use ryo::linter as sdk;
use std::{error::Error, io::Write};

/// Supplies the local provider and completion callbacks with the image runner’s concrete kit.
#[derive(Clone)]
struct ImageKit;

impl instrumentation::Instruments for ImageKit {
    type Start = ();
    fn enter(&self, _: instrumentation::PointName) {}
    fn leave(&self, _: (), _: &[instrumentation::MeasurementCount]) {}
    fn outcome(&self, _: instrumentation::PointName, _: instrumentation::OutcomeName) {}
}

/// Findings 7 and 8, profile_tools/src/lib.rs:51-91. Distinguish unavailable load from a measured zero on the public observer.
fn observe(command: &benchmark_consumer::profile_tools::CommandLine, dir: &std::path::Path) -> std::io::Result<()> {
    use benchmark_consumer::profile_tools::{self, LoadAverage, LoadReading, Observer};
    let run = profile_tools::observe(command, Observer::Native, dir)?;
    let zero = f64::from(LoadAverage::from(0.0));
    match run.load.after {
        LoadReading::Unavailable => Err(std::io::Error::other("load unavailable")),
        LoadReading::Measured(sample) => {
            if f64::from(sample) == zero { Ok(()) } else { Err(std::io::Error::other("nonzero load")) }
        }
    }
}

/// Composes the image runner with a local provider, findings finalizer and completion callback.
fn image_run(out: &mut impl Write) -> Result<(), Box<dyn Error>> {
    use benchmark_consumer::ryo_lint_images::{run, ProviderError, ProviderSetting, ProviderTarget};
    let mut finished = false;
    run(
        |target, _: ImageKit, _: &mut sdk::LanguageRegistrations<ImageKit>| match target {
            ProviderTarget::Default => Ok("local".to_owned().into()),
            ProviderTarget::Explicit(view) => Err(ProviderError::Unsupported(ProviderSetting::from(
                <&str>::from(view).to_owned(),
            ))),
        },
        |findings| findings.dedup(),
        ImageKit,
        |_| finished = true,
    )?;
    writeln!(out, "completed={finished}")?;
    Ok(())
}

/// P3.30, profile_workload.rs:64-174. Carry the paired evidence, timeouts, totals and report callback to the writer.
fn profile_workload(dir: &std::path::Path, out: &mut impl Write, command: benchmark_consumer::profile_tools::CommandLine,
                    other: benchmark_consumer::profile_tools::ProfileRun<'_>,
                    same_image: bool,
                    make: impl FnMut(benchmark_consumer::profile_tools::Observer, &std::path::Path)
                        -> std::io::Result<benchmark_consumer::profile_tools::CommandLine>) -> std::io::Result<()> {
    use benchmark_consumer::profile_tools as tools;
    let exits = tools::ExpectedExits::new(vec![0.into()]);
    let run = tools::collect(dir, &exits, std::time::Duration::from_secs(1), make,
        |_| tools::observe(&command, tools::Observer::Native, dir))?;
    if matches!(tools::same_stdout(&run.profile.native, &run.value, tools::Observer::Native)?,
                tools::OutputAgreement::Different) { return Err(std::io::Error::other("answers differ")); }
    tools::run_table(out, &[tools::ObservationRow { title: tools::ReportTitle::from("Native".to_owned()),
                                                    observation: &run.profile.native }])?;
    tools::report(out, &run.profile, dir, |output, heap| {
        let calls = u64::from(&heap.allocations);
        let bytes = u128::from(&heap.bytes);
        if same_image {
            writeln!(output, "| Ordinary with Heaptrack | {calls} | {bytes} |\n")?;
            writeln!(output, "All passes use the same allocator image.")
        } else {
            writeln!(output, "| Ordinary | Collection unavailable | Collection unavailable |")?;
            writeln!(output, "| Heap-compatible | {calls} | {bytes} |\n")?;
            writeln!(output, "Allocation-count parity is unverified.")
        }
    })?;
    tools::compare(out, tools::ProfileRun { profile: &run.profile, directory: dir }, other)?;
    let totals = tools::heap_totals(dir)?;
    writeln!(out, "{} {} {}", u64::from(totals.allocations), u128::from(totals.bytes),
             u64::from(tools::peak_rss(&run.profile)?))?;
    if let tools::InstructionReading::Measured(count) = tools::instruction_total(&run.profile, dir)? {
        writeln!(out, "{}", u64::from(count))?;
    }
    Ok(())
}

/// P3.31, measurements/types.rs:13 and worker_command/value.rs:21. Preserve absence and worker protocol.
fn phase_and_protocol(measurement: benchmark_consumer::benchmark_contracts::domain::measurements::types::Measurement, word: &str, path: &std::path::Path)
    -> (bool, bool, bool) {
    use benchmark_consumer::benchmark::application::check_profile::service::{registered, Registration};
    use benchmark_consumer::benchmark::domain::command_line::types::{WorkerTracing,
        worker_command::value::{WorkerCommand, WorkerProtocol}};
    use benchmark_consumer::benchmark_contracts::domain::measurements::types::PhaseObservation;
    assert_eq!(<&str>::from(WorkerCommand::from(word)), word);
    (matches!(measurement.phases, PhaseObservation::Measured(_)),
     matches!(WorkerCommand::from(word).tracing(), WorkerProtocol::Worker(WorkerTracing::Disabled)),
     matches!(registered(path), Registration::Registered))
}

/// Report headings and rejected settings lend and return the exact caller-supplied spelling.
fn report_text(title: String, setting: String) {
    use benchmark_consumer::{profile_tools::ReportTitle, ryo_lint_images::ProviderSetting};
    let label = ReportTitle::from(title.clone());
    let rejected = ProviderSetting::from(setting.clone());
    assert_eq!(label.as_ref(), title);
    assert_eq!(rejected.as_ref(), setting);
    assert_eq!(String::from(label), title);
    assert_eq!(String::from(rejected), setting);
}
