//! Replay native Ruff admission and measure each signed public method at both input sizes.
use divan::Divan;
use instrumentation::{Instruments, Off};
use ryo_replay::{Capture, ReplayError, Suite};
use ryo_ryoql::check::types::{CallBinding, ModuleChecks};
use suites::pattern::PatternReplay;

use ryo_ryoql::parse::interface::ParseServicePort;
use std::io;
use std::io::{Error, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::check::{BASE_INPUTS, CheckReplay, SummaryReplay};
use suites::checking::{CheckingReplay, SignatureReplay};
use suites::expanding::{ExpandingReplay, RootLinkReplay};
use suites::fragment_binding::{ArgumentsReplay, BindingReplay};
use suites::kind_conditions::{ConditionsReplay, LocationReplay, SiteReplay};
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
        ryo_ryoql::ryo_ql_syntax::factory::new(suites::check::grammar(kit.clone()), kit.clone());
    ryo_ryoql::factory::new(reader, kit)
}

/// Compose independent control readers outside the timed checker.
fn verify_binding(capture: &Capture, expected: &[String]) -> Result<(), ReplayError> {
    suites::fragment_binding::verify_invocation(
        capture,
        expected,
        &suites::check::reader(Off),
        &ryo_ryoql::program::factory::new(Off),
        &ModuleChecks {
            checking: ryo_ryoql::checking::factory::new(Off),
            rooting: ryo_ryoql::rooting::factory::new(suites::check::operators(Off), Off),
            expanding: suites::check::expansion(Off),
            linking: ryo_ryoql::linking::factory::new(Off),
        },
        &CallBinding {
            binding: ryo_ryoql::fragment_binding::factory::new(Off),
            remapping: ryo_ryoql::remapping::factory::new(Off),
        },
    )
}
/// Exercise the control document using the selected lexical and statement readers.
fn verify_tokens(capture: &Capture) -> Result<(), ReplayError> {
    let tokens = || ryo_ryoql::query_tokens::factory::new(Off);
    let syntax = || ryo_ryoql::query_syntax::factory::new(tokens(), Off);
    suites::query_tokens::verify_grammar(
        capture,
        tokens(),
        syntax(),
        ryo_ryoql::program_line::factory::new(syntax(), tokens(), Off),
    )
}

/// Run the selected package replay cases across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let subject_dir = fixtures::subject_dir();
    let mut suite = Suite::from_env(io::stdout())?;
    let structural_case = Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/structural/projection"),
    );
    suite.run::<PatternReplay>(&structural_case)?;
    suite.run_corpus_matrix_with::<CheckReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<SyntaxReplay, _>(&subject_dir, suites::check::reader)?;
    suite.run_corpus_matrix_with::<ParseReplay, _>(&subject_dir, parser)?;
    suite.run_corpus_matrix_with::<BindingReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<CheckingReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<SummaryReplay, _>(&subject_dir, |kit| {
        suites::check::checker(kit.at_point("ryoql.check.summary"))
    })?;
    suite.run_corpus_matrix_with::<ReadReplay, _>(&subject_dir, suites::check::reader)?;
    suite.run_corpus_matrix_with::<RulesReplay, _>(&subject_dir, |kit| {
        parser(kit.at_point("ryoql.parse.rules"))
    })?;
    suite.run_corpus_matrix_with::<ColumnsReplay, _>(&subject_dir, |kit| {
        suites::check::checker(
            kit.at_point("ryo_ryoql::observation_inputs::service::validate_local_input"),
        )
    })?;
    suite.run_corpus_matrix_with::<SignatureReplay, _>(&subject_dir, |kit| {
        suites::check::checker(kit.at_point("ryo_ryoql::checking::service::fragments_checked"))
    })?;
    suite.run_corpus_matrix_with::<AttributionReplay, _>(&subject_dir, |kit| {
        suites::check::checker(kit.at_point("ryo_ryoql::rooting::service::attribute_root"))
    })?;
    suite.run_corpus_matrix_with::<RootLinkReplay, _>(&subject_dir, |kit| {
        suites::check::checker(kit.at_point("ryo_ryoql::expanding::service::prepare_root_link"))
    })?;
    suite.run_corpus_matrix_with::<EmitReplay, _>(&subject_dir, |kit| {
        suites::check::checker(
            kit.at_point("ryo_ryoql::validation::service::check_program_outputs"),
        )
    })?;
    suite.run_corpus_matrix_with::<SiteReplay, _>(
        &subject_dir,
        ryo_ryoql::kind_conditions::factory::new,
    )?;
    suite.run_corpus_matrix_with::<LocalReplay, _>(
        &subject_dir,
        ryo_ryoql::observation_inputs::factory::new,
    )?;
    suite.run_corpus_matrix_with::<LinkedReplay, _>(&subject_dir, suites::check::validator)?;
    suite.run_corpus_matrix_with::<FirstUseReplay, _>(&subject_dir, |kit| {
        suites::check::checker(kit.at_point("ryo_ryoql::operation_shapes::service::operators_used"))
    })?;
    suite.run_corpus_matrix_with::<CallLinkReplay, _>(&subject_dir, |kit| {
        suites::check::checker(kit.at_point("ryo_ryoql::linking::service::link_call"))
    })?;
    suite.run_corpus_matrix_with::<ArgumentsReplay, _>(&subject_dir, |kit| {
        (
            suites::check::checker(
                kit.at_point("ryo_ryoql::fragment_binding::service::bind_arguments"),
            ),
            verify_binding,
        )
    })?;
    suite.run_corpus_matrix_with::<RemapReplay, _>(&subject_dir, |kit| {
        suites::check::checker(kit.at_point("ryo_ryoql::remapping::service::remap_select"))
    })?;
    replay_readers(&mut suite, &subject_dir)?;
    suite.run_corpus_matrix_with::<LocationReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<ConditionsReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<ExpandingReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<LinkingReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<ObservationInputsReplay, _>(
        &subject_dir,
        suites::check::checker,
    )?;
    suite
        .run_corpus_matrix_with::<OperationShapesReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<ProgramLineReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<ProgramTextReplay, _>(&subject_dir, suites::check::reader)?;
    suite.run_with::<SyntaxPathReplay, _>(
        Capture::manifest(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/program_text/syntax_path"),
        ),
        suites::check::checker,
    )?;
    suite.run_corpus_matrix_with::<RemappingReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<RootingReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<ValidationReplay, _>(&subject_dir, suites::check::checker)?;
    suite
        .run_corpus_matrix_with::<ProgramProgramReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<QuerySyntaxReplay, _>(&subject_dir, suites::check::checker)?;
    suite.run_corpus_matrix_with::<QueryTokensReplay, _>(&subject_dir, suites::check::checker)?;
    suite.finish()
}
/// Exercise each grammar reader using its selected instrumentation point.
fn replay_readers(suite: &mut Suite, subject_dir: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<ProgramReplay, _>(subject_dir, |kit| {
        suites::check::grammar(kit.at_point("ryo_ryoql::program_text::service::program"))
    })?;
    suite.run_corpus_matrix_with::<ModuleReplay, _>(subject_dir, |kit| {
        suites::check::grammar(kit.at_point("ryo_ryoql::program_text::service::fragment_program"))
    })?;
    suite.run_corpus_matrix_with::<IdentityReplay, _>(subject_dir, |kit| {
        suites::check::reader(kit.at_point("ryo_ryoql::program::service::assign_root"))
    })?;
    suite.run_corpus_matrix_with::<ProgramLineEmitReplay, _>(subject_dir, |kit| {
        suites::check::checker(kit.at_point("ryo_ryoql::program_line::service::emit_line"))
    })?;
    suite.run_corpus_matrix_with::<ExpressionReplay, _>(subject_dir, |kit| {
        suites::check::reader(kit.at_point("ryo_ryoql::query_syntax::service::expression"))
    })?;
    suite.run_corpus_matrix_with::<CallReplay, _>(subject_dir, |kit| {
        (
            suites::check::reader(kit.at_point("ryo_ryoql::query_tokens::service::call")),
            verify_tokens,
        )
    })?;
    Ok(())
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
    let args: Vec<_> = ryo_replay::bench_args(std::env::args().skip(1)).collect();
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
