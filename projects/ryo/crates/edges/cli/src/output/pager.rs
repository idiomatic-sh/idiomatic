//! A long answer on a terminal goes through the user's pager, `PAGER` or `less -FRX`, as
//! git, gh and jj page (clig.dev, Output). `PAGER` is the one environment variable a
//! command line reads, the `pager` exception `no-env-reads` names; this module, which
//! starts the pager, is the terminal's boundary.
//! Missing pager executables fall back to writing straight to the destination; other spawn or wait errors
//! propagate to the caller.
use crate::output::render::types::{PagerTarget, Stream};
use anstream::{AutoStream, ColorChoice};
use std::ffi::OsString;
use std::io::{ErrorKind, IsTerminal as _, Result as IoResult, Write as _};
use std::process::{Child, Command, ExitStatus, Stdio};

#[cfg(test)]
#[path = "pager_test.rs"]
mod tests;

/// A configured terminal pager program and its arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PagerCommand {
    /// Executable name or path.
    program: String,
    /// Arguments passed to the executable.
    args: Vec<String>,
}

impl PagerCommand {
    /// Default pager command (`less -FRX`): quit when the answer fits one screen, keep ANSI
    /// styles, and leave output on the screen.
    #[must_use = "inject the default PagerCommand into RenderTerminalAdapter"]
    pub(crate) fn default_less() -> Self {
        Self {
            program: "less".to_owned(),
            args: vec!["-FRX".to_owned()],
        }
    }

    /// Resolves the pager from the `PAGER` environment variable, falling back to `less -FRX` when
    /// unset and returning `None` when empty or `cat`.
    #[must_use = "inject the resolved Option<PagerCommand> into RenderTerminalAdapter"]
    pub(crate) fn from_env() -> Option<Self> {
        Self::from_var(std::env::var_os("PAGER"))
    }

    /// Parses `variable` (`PAGER`) into a pager command: unset yields `less -FRX`, empty or
    /// `cat` yields `None` (no paging), and any other value splits on whitespace.
    #[must_use = "use the parsed Option<PagerCommand> to decide whether to spawn a pager"]
    pub(crate) fn from_var(variable: Option<OsString>) -> Option<Self> {
        let Some(variable) = variable else {
            return Some(Self::default_less());
        };
        let text = variable.to_string_lossy();
        let mut words = text.split_whitespace();
        let program = words.next().filter(|word| *word != "cat")?;
        Some(Self {
            program: program.to_owned(),
            args: words.map(str::to_owned).collect(),
        })
    }

    /// Builds a [`std::process::Command`] from this pager specification.
    #[must_use = "spawn the configured pager command"]
    pub(crate) fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        let _: &mut Command = command.args(&self.args);
        command
    }
}

/// Spawns `pager` when `target` is [`PagerTarget::Console`] and stdout is a terminal, returning
/// the child process together with stdout's resolved color choice.
///
/// # Errors
///
/// Returns any spawn failure other than a missing pager executable (`NotFound`).
pub(crate) fn open_pager(
    pager: Option<&PagerCommand>,
    target: PagerTarget,
) -> IoResult<Option<(Child, ColorChoice)>> {
    let stdout = std::io::stdout();
    let Some(configured) = pager.filter(|_| target == PagerTarget::Console && stdout.is_terminal())
    else {
        return Ok(None);
    };
    let choice = AutoStream::choice(&stdout);
    Ok(spawned(configured.command())?.map(|child| (child, choice)))
}

/// Pipes `text` into a spawned pager `child` styled according to `choice`, then waits for it to exit.
/// A pager the user quit early (`BrokenPipe`) took what they wanted.
///
/// # Errors
///
/// Returns an I/O error if writing to the pager fails for reasons other than `BrokenPipe` or if
/// waiting on the child process fails.
pub(crate) fn write_pager(mut child: Child, choice: ColorChoice, text: &str) -> IoResult<()> {
    let written = child.stdin.take().map_or(Ok(()), |pipe| {
        let mut styled = Stream::pager(pipe, choice);
        styled.write_all(text.as_bytes())?;
        styled.flush()
    });
    // The pager's own exit status is the user's business (they may quit any way they like); only waiting matters.
    let _: ExitStatus = child.wait()?;
    match written {
        Err(failed) if failed.kind() == ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

/// Starts `command` with piped stdin; returns `Ok(None)` when the executable is not installed so
/// the answer goes straight to the destination. Any other spawn failure propagates.
///
/// # Errors
///
/// Returns any spawn error other than [`std::io::ErrorKind::NotFound`].
pub(crate) fn spawned(mut command: Command) -> IoResult<Option<Child>> {
    match command.stdin(Stdio::piped()).spawn() {
        Ok(child) => Ok(Some(child)),
        Err(missing) if missing.kind() == ErrorKind::NotFound => Ok(None),
        Err(failed) => Err(failed),
    }
}
