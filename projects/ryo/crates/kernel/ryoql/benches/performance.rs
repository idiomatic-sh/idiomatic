//! Replay native Ruff admission and measure each signed public method at both input sizes.
mod fixtures;
mod suites;
use std::io::{self, Write as _};
use std::process::{Command, Stdio};
use suites::check::BASE_INPUTS;
/// All ten public operations required by I11.
const SUBJECTS: &[&str] = &[
    "syntax_read",
    "syntax_root",
    "syntax_fragment",
    "syntax_bundle",
    "parse_rules",
    "parse_modules",
    "check",
    "check_parsed",
    "check_locate",
    "check_summary",
];
/// Direct historic operations and native caller compositions producing the same result.
const COMPARABLE: &[&str] = &[
    "syntax_read",
    "syntax_root",
    "syntax_fragment",
    "syntax_bundle",
    "parse_rules",
    "parse_modules",
    "check_locate",
    "check_summary",
];
/// The new front-only admission boundary. Build 139 always lowered plans after validation.
const NEW_OPERATIONS: &[&str] = &["check", "check_parsed"];
/// Register one documented method at the two signed growth sizes.
macro_rules! register {
    ($role:ident, $name:ident) => {
        #[divan::bench(args=[BASE_INPUTS,4*BASE_INPUTS])]
        fn $name(bencher: divan::Bencher<'_, '_>, size: u16) {
            let measured = suites::$role::$name(bencher, size);
            assert!(
                measured.is_ok(),
                "could not measure {} at {} inputs: {measured:?}",
                stringify!($name),
                size
            );
        }
    };
}
register!(ryo_ql_syntax, syntax_read);
register!(ryo_ql_syntax, syntax_root);
register!(ryo_ql_syntax, syntax_fragment);
register!(ryo_ql_syntax, syntax_bundle);
register!(parse, parse_rules);
register!(parse, parse_modules);
register!(check, check);
register!(check, check_parsed);
register!(check, check_locate);
register!(check, check_summary);
/// Supply the production parser before opening a measured batch.
fn parser<I>(kit: I) -> impl ryo_ryoql::parse::interface::ParseServicePort
where
    I: instrumentation::Instruments,
{
    let reader = ryo_ryoql::RyoQlSyntaxService::<suites::check::Environment<I>>::new(
        suites::check::grammar(kit.clone()),
        kit.clone(),
    );
    ryo_ryoql::factory::new(reader, kit)
}

/// Run the selected package replay cases across the standard four-corpus matrix.
fn replay() -> Result<(), ryo_replay::ReplayError> {
    let subject_dir = fixtures::subject_dir();
    let mut suite = ryo_replay::Suite::from_env(io::stdout())?;
    suite
        .run_corpus_matrix::<suites::check::CheckReplay<ryo_replay::RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::ryo_ql_syntax::SyntaxReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix_with::<suites::parse::ParseReplay, _>(&subject_dir, parser)?;
    suite.run_corpus_matrix::<suites::binding::BindingReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::checking::CheckingReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::check::SummaryReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::ryo_ql_syntax::ReadReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix_with::<suites::parse::RulesReplay, _>(&subject_dir, |kit| {
        parser(kit.at_point("ryoql.parse.rules"))
    })?;
    suite.run_corpus_matrix::<suites::observation_inputs::ColumnsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::checking::SignatureReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::rooting::AttributionReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::expanding::RootLinkReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::validation::EmitReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::conditions::SiteReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::observation_inputs::LocalReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::validation::LinkedReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::operation_shapes::FirstUseReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::linking::CallLinkReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::binding::ArgumentsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::remapping::RemapReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::program_text::ProgramReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::program_text::ModuleReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::program::IdentityReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::program_line::EmitReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::query_syntax::ExpressionReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::query_tokens::CallReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::conditions::LocationReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::conditions::ConditionsReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::expanding::ExpandingReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::linking::LinkingReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::observation_inputs::ObservationInputsReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::operation_shapes::OperationShapesReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::program_line::ProgramLineReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::program_text::ProgramTextReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run::<suites::program_text::SyntaxPathReplay<ryo_replay::RecordingKit>>(
        ryo_replay::Capture::manifest(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/program_text/syntax_path"),
        ),
    )?;
    suite.run_corpus_matrix::<suites::remapping::RemappingReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::rooting::RootingReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::validation::ValidationReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::program::ProgramReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::query_syntax::QuerySyntaxReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.run_corpus_matrix::<suites::query_tokens::QueryTokensReplay<ryo_replay::RecordingKit>>(
        &subject_dir,
    )?;
    suite.finish()
}
/// Run the growth kernel and retain its Divan report.
fn divan_report(program: &std::path::Path, samples: u32) -> io::Result<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(io::Error::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(io::Error::other)
}

/// Print both the original Divan table and its per-element costs.
fn growth(samples: u32) -> io::Result<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, u32::from(BASE_INPUTS), &mut output)
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            divan::Divan::default()
                .sample_count(count.parse::<u32>().map_err(io::Error::other)?)
                .run_benches();
        }
        [flag] if flag == "--stock-worker" => {
            ryo_replay::benches::worker::run(
                SUBJECTS,
                u32::from(BASE_INPUTS),
                env!("CARGO_CRATE_NAME"),
                io::stdin().lock(),
            )?;
        }
        [flag, reference] if flag == "--compare-growth" => {
            let program = std::env::current_exe()?.canonicalize()?;
            let reference = std::path::Path::new(reference).canonicalize()?;
            if reference == program {
                return Err(io::Error::other("choose a separate reference bench"));
            }
            writeln!(
                io::stdout().lock(),
                "package={} reference={} candidate={}",
                env!("CARGO_PKG_NAME"),
                reference.display(),
                program.display()
            )?;
            let receipt = ryo_replay::benches::comparison::receipt_directory()?;
            writeln!(
                io::stdout(),
                "Native observation directory: {}",
                receipt.display()
            )?;
            ryo_replay::benches::comparison::compare_with_new_operations(
                COMPARABLE,
                NEW_OPERATIONS,
                u32::from(BASE_INPUTS),
                &reference,
                &program,
                &receipt,
            )?;
        }
        [flag, ..] if flag == "--compare-growth" || flag.starts_with("--compare-growth=") => {
            return Err(io::Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(io::Error::other);
            let measurements = growth(3);
            cases.and(measurements)?;
        }
        _ => replay().map_err(io::Error::other)?,
    }
    Ok(())
}
