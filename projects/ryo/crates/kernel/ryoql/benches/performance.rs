//! Replay native Ruff admission and measure each signed public method at both input sizes.
use divan::Divan;
use instrumentation::Instruments;
use ryo_replay::{Capture, RecordingKit, ReplayError, Suite};
use ryo_ryoql::RyoQlSyntaxService;
use ryo_ryoql::parse::interface::ParseServicePort;
use std::io;
use std::io::{Error, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::binding::{ArgumentsReplay, BindingReplay};
use suites::check::{BASE_INPUTS, CheckReplay, Environment, SummaryReplay};
use suites::checking::{CheckingReplay, SignatureReplay};
use suites::conditions::{ConditionsReplay, LocationReplay, SiteReplay};
use suites::expanding::{ExpandingReplay, RootLinkReplay};
use suites::linking::{CallLinkReplay, LinkingReplay};
use suites::observation_inputs::{ColumnsReplay, LocalReplay, ObservationInputsReplay};
use suites::operation_shapes::{FirstUseReplay, OperationShapesReplay};
use suites::parse::{ParseReplay, RulesReplay};
use suites::program::{IdentityReplay, ProgramReplay as ProgramProgramReplay};
use suites::program_line::{EmitReplay as ProgramLineEmitReplay, ProgramLineReplay};
use suites::program_text::{ModuleReplay, ProgramReplay, ProgramTextReplay, SyntaxPathReplay};
use suites::query_syntax::{ExpressionReplay, QuerySyntaxReplay};
use suites::query_tokens::{CallReplay, QueryTokensReplay};
use suites::remapping::{RemapReplay, RemappingReplay};
use suites::rooting::{AttributionReplay, RootingReplay};
use suites::ryo_ql_syntax::{ReadReplay, SyntaxReplay};
use suites::validation::{EmitReplay, LinkedReplay, ValidationReplay};
mod fixtures;
mod suites;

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
fn parser<I>(kit: I) -> impl ParseServicePort
where
    I: Instruments,
{
    let reader =
        RyoQlSyntaxService::<Environment<I>>::new(suites::check::grammar(kit.clone()), kit.clone());
    ryo_ryoql::factory::new(reader, kit)
}

/// Run the selected package replay cases across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir = fixtures::subject_dir();
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix::<CheckReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<SyntaxReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix_with::<ParseReplay, _>(&subject_dir, parser)?;
    suite.run_corpus_matrix::<BindingReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<CheckingReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<SummaryReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<ReadReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix_with::<RulesReplay, _>(&subject_dir, |kit| {
        parser(kit.at_point("ryoql.parse.rules"))
    })?;
    suite.run_corpus_matrix::<ColumnsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<SignatureReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<AttributionReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<RootLinkReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<EmitReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<SiteReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<LocalReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<LinkedReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<FirstUseReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<CallLinkReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<ArgumentsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<RemapReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<ProgramReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<ModuleReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<IdentityReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<ProgramLineEmitReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<ExpressionReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<CallReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<LocationReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<ConditionsReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<ExpandingReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<LinkingReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<ObservationInputsReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<OperationShapesReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<ProgramLineReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<ProgramTextReplay<RecordingKit>>(&subject_dir)?;
    suite.run::<SyntaxPathReplay<RecordingKit>>(Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/program_text/syntax_path"),
    ))?;
    suite.run_corpus_matrix::<RemappingReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<RootingReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<ValidationReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<ProgramProgramReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<QuerySyntaxReplay<RecordingKit>>(&subject_dir)?;
    suite.run_corpus_matrix::<QueryTokensReplay<RecordingKit>>(&subject_dir)?;
    suite.finish()
}
/// Run the growth kernel and retain its Divan report.
fn divan_report(program: &Path, samples: u32) -> IoResult<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(Error::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(Error::other)
}

/// Print both the original Divan table and its per-element costs.
fn growth(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, u32::from(BASE_INPUTS), &mut output)
}

fn main() -> IoResult<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            Divan::default()
                .sample_count(count.parse::<u32>().map_err(Error::other)?)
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
            let reference = Path::new(reference).canonicalize()?;
            if reference == program {
                return Err(Error::other("choose a separate reference bench"));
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
            return Err(Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(Error::other);
            let measurements = growth(3);
            cases.and(measurements)?;
        }
        _ => replay().map_err(Error::other)?,
    }
    Ok(())
}
