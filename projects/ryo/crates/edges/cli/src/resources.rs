//! The command tree: `<resource> <command>`, one module per resource, and what the
//! command line itself answers: help, the version, usage errors, `--no-color` and a panic.
use crate::outcome::Outcome;
use crate::output::FormatSwitch;
use crate::output::render::types::{CapturedBytes, InvocationOutcome, OutputMode};
use anstream::ColorChoice;
use clap::{Arg, ArgAction, Command, CommandFactory, Error as ClapError};
use query::QueryCommand;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::process::ExitCode;

pub(crate) mod factory;
mod service;
#[cfg(test)]
mod service_test;

pub(crate) mod query;

/// The arguments handed to the runner, including the program name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandLine(pub Vec<OsString>);

/// The command line: a resource, then a command.
#[derive(clap::Parser)]
#[command(name = "ryo", version, about)]
#[command(propagate_version = true, after_help = SUPPORT, arg = no_color())]
struct Cli {
    /// The project's directory, where the command reads: this directory only, no ancestor is searched [default: the current directory].
    #[arg(long, global = true)]
    root: Option<String>,
    /// `--format` and its spellings: how the answer is printed.
    #[command(flatten)]
    output: FormatSwitch,
    /// The resource the command line names, with its command.
    #[command(subcommand)]
    resource: Resource,
}

/// The resources.
#[derive(clap::Subcommand)]
pub(crate) enum Resource {
    /// RyoQL queries: check one, or run it over a repository.
    #[command(subcommand)]
    Query(QueryCommand),
}

/// Run successive command lines against the same startup environment.
pub trait CliRunnerServicePort {
    /// Parses `arguments`, composes the requested command with the runner's `kit`, prints its
    /// answer in the chosen format, and returns the process exit code (`0` success, `1` failure,
    /// `2` error).
    ///
    /// A panic inside command execution is caught, reported on stderr with issue-filing
    /// instructions, and turned into exit code `2` after settling the run's progress line.
    #[must_use = "return the process ExitCode to the caller"]
    fn run(&self, arguments: CommandLine) -> ExitCode;

    /// Return the answer bytes and exit status without touching process stdout or opening
    /// a pager. Progress and diagnostics still use stderr. The full answer is held in memory.
    #[must_use = "inspect the command status and answer"]
    fn run_captured(&self, arguments: CommandLine) -> (ExitCode, Vec<u8>);
}

/// The command tree, which the generated command-line contract test walks.
#[must_use = "inspect or run the constructed CLI command tree"]
pub fn command() -> Command {
    // The format is the command line's, taken anywhere on it.
    ["format", "json", "quiet"]
        .into_iter()
        .fold(<Cli as CommandFactory>::command(), |tree, id| {
            tree.mut_arg(id, |argument| argument.global(true))
        })
}

/// Where to report a problem, printed under the top-level help.
const SUPPORT: &str = concat!(
    "Report a problem: ",
    env!("CARGO_PKG_REPOSITORY"),
    "/issues"
);

/// `--no-color`, which every command takes: no styles, wherever the output goes.
#[must_use = "attach the --no-color argument to the CLI command"]
fn no_color() -> Arg {
    Arg::new("no-color")
        .long("no-color")
        .global(true)
        .action(ArgAction::SetTrue)
        .help("Print no styles, wherever the output goes, as `NO_COLOR` does")
}

/// Drops every style before anything is written when `arguments` hold `--no-color`
/// before any `--`: clap prints help and usage errors before the switch is parsed.
fn color(arguments: &[OsString]) {
    if arguments
        .iter()
        .take_while(|argument| *argument != "--")
        .any(|argument| argument == "--no-color")
    {
        ColorChoice::Never.write_global();
    }
}

/// Replaces Rust's panic message with what happened, where, and where to report it, on
/// stderr; the command then ends as [`crate::outcome::Outcome::Error`], never with Rust's 101.
fn report_panics() {
    std::panic::set_hook(Box::new(crate::output::panicked));
}

/// Delivers clap's own answer: help, version, or usage error. In [`OutputMode::Capture`],
/// successful help and version responses are captured without touching process stdout; usage errors
/// always go to stderr. A reader that closed the pipe does not make help fail.
fn usage(error: &ClapError, mode: OutputMode) -> InvocationOutcome {
    if !error.use_stderr() && mode == OutputMode::Capture {
        return InvocationOutcome {
            outcome: Outcome::Success,
            captured: CapturedBytes::new(error.render().to_string().into_bytes()),
        };
    }
    let outcome = if error.use_stderr() {
        Outcome::Error
    } else {
        Outcome::Success
    };
    let final_outcome = match error.print() {
        Err(failed) if failed.kind() != ErrorKind::BrokenPipe => Outcome::Error,
        Ok(()) | Err(_) => outcome,
    };
    InvocationOutcome::uncaptured(final_outcome)
}
