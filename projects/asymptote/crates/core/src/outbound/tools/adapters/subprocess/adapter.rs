//! The tools port, implemented with `std::process` and `process-wrap`: a tool leads a process group of its own (a
//! job object on Windows), so its timeout kills everything it spawned; both pipes drain on threads of their own, so
//! neither fills and blocks it. Its group is out of reach of the terminal's Ctrl-C, so it is noted in the connection
//! the edge opened while it runs, for the edge to stop when a signal ends the command.

use std::collections::BTreeSet;
use std::io::Read as _;
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use process_wrap::std::CommandWrap;
#[cfg(windows)]
use process_wrap::std::JobObject;
#[cfg(unix)]
use process_wrap::std::{ProcessGroup, ResetSigmask};

use super::connection::ToolsConnection;
use super::constants::{
    EMPTY, INCOMPLETE_BATCH_SLOT, MAX_OUTPUT, PHASE_DONE, PHASE_START, POLL, PROGRESS_TARGET,
    REMOVED, SET, STATUS_OK, STATUS_SIGNALLED, STATUS_TIMED_OUT, STATUS_UNSTARTABLE,
};
#[cfg(windows)]
use super::constants::{EXTENSIONS, PATH};
use crate::outbound::tools::interface::ToolsPort;
use crate::outbound::tools::types::{
    ActiveRuns, Batch, BatchSchedule, Captured, Completion, Completions, Ending, ExclusiveRun,
    ExitCode, GroupId, Invocation, ScheduledInvocation, SlotAvailability, SlotIndex, SlotOutcome,
    StartProblem,
};
use asymptote_values::domain::manifest::types::{Argument, Isolation};
use asymptote_values::domain::reports::types::Size;

/// The subprocess tools adapter.
#[derive(Debug)]
pub(crate) struct ToolsSubprocessAdapter {
    /// Where the running tools' groups are noted, for the edge that opened it.
    pub connection: ToolsConnection,
}

/// A completion that never ran.
fn unstartable(reason: impl std::fmt::Display) -> Completion {
    Completion {
        ending: Ending::Unstartable(StartProblem(reason.to_string().into())),
        stdout: Captured::default(),
        stderr: Captured::default(),
    }
}

impl ToolsPort for ToolsSubprocessAdapter {
    fn run(&self, invocation: &Invocation) -> Completion {
        let Some((program, arguments)) = invocation.argv.0.split_first() else {
            return unstartable(EMPTY);
        };
        let mut command = Command::new(found(program));
        let hook_variables: &[&str] = match invocation.tree {
            crate::outbound::tools::types::ExecutionTree::Working => &[],
            crate::outbound::tools::types::ExecutionTree::Staged => {
                &asymptote_values::domain::git::constants::HOOK_VARIABLES
            }
        };
        // The builder hands back the command it configures; only its effect on `command` is wanted.
        let _: &mut Command = REMOVED
            .iter()
            .chain(hook_variables)
            .fold(
                command
                    .args(arguments.iter().map(|argument| &*argument.0))
                    .current_dir(&*invocation.directory.0)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped()),
                |command, key| command.env_remove(key),
            )
            .envs(SET);
        self.connection.configure_artifacts(&mut command);
        // The tool starts with no signal blocked, whatever the command blocks to take its own.
        #[cfg(unix)]
        let spawned = CommandWrap::from(command)
            .wrap(ProcessGroup::leader())
            .wrap(ResetSigmask)
            .spawn();
        #[cfg(windows)]
        let spawned = CommandWrap::from(command).wrap(JobObject).spawn();
        #[cfg(not(any(unix, windows)))]
        let spawned = CommandWrap::from(command).spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => return unstartable(format!("{}: {error}", program.0)),
        };
        // The group leader's id is the group's.
        let group = GroupId(child.id());
        self.connection.started(group);
        let stdout = Arc::new(Mutex::new(Captured::default()));
        let stderr = Arc::new(Mutex::new(Captured::default()));
        let readers = [
            drain(child.stdout().take(), Arc::clone(&stdout)),
            drain(child.stderr().take(), Arc::clone(&stderr)),
        ];
        let timeout = Duration::from_secs(invocation.timeout.0);
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => self.connection.end_if_stopping(child.as_mut()),
                Err(error) => {
                    self.connection.ended(group);
                    return unstartable(error);
                }
            }
            if started.elapsed() >= timeout {
                // Best effort: a group that already ended cannot be killed, and the run is a timeout either way.
                drop(child.kill());
                drop(child.wait());
                break None;
            }
            std::thread::sleep(POLL);
        };
        // Its output is complete when every process holding its pipes has ended too; one it left in its group is
        // still its work, held to the same deadline. A reader blocked on a process outside the killed group is
        // abandoned, since waiting there would defeat the timeout.
        let status = status.and_then(|status| {
            while !readers
                .iter()
                .flatten()
                .all(std::thread::JoinHandle::is_finished)
            {
                if started.elapsed() >= timeout {
                    // Best effort, as above: the run is a timeout whether or not the kill lands.
                    drop(child.start_kill());
                    return None;
                }
                std::thread::sleep(POLL);
            }
            Some(status)
        });
        if status.is_some() {
            for reader in readers.into_iter().flatten() {
                // A reader that panicked leaves its capture as it was; the run's ending stands.
                drop(reader.join());
            }
        }
        self.connection.ended(group);
        let ending = match status {
            None => Ending::TimedOut,
            Some(status) => status
                .code()
                .map_or(Ending::Signalled, |code| Ending::Exited(ExitCode(code))),
        };
        Completion {
            ending,
            stdout: take(&stdout),
            stderr: take(&stderr),
        }
    }

    fn run_batch(&self, batch: &Batch) -> Completions {
        execute_batch(batch, |invocation| self.run(invocation))
    }
}

/// Whether `isolation` can start given the currently active invocations in `schedule`.
fn slot_availability(schedule: &BatchSchedule, isolation: &Isolation) -> SlotAvailability {
    if schedule.exclusive == ExclusiveRun::Active {
        return SlotAvailability::Blocked;
    }
    match isolation {
        Isolation::Shared => SlotAvailability::Ready,
        Isolation::Locked(name) if !schedule.locks.contains(name) => SlotAvailability::Ready,
        Isolation::Exclusive if schedule.active == ActiveRuns(0_usize) => SlotAvailability::Ready,
        Isolation::Locked(_) | Isolation::Exclusive => SlotAvailability::Blocked,
    }
}

/// Claims the earliest pending invocation compatible with currently running work.
fn claim_slot(
    schedule: &mut BatchSchedule,
    invocations: &[ScheduledInvocation],
) -> Option<SlotIndex> {
    let position = schedule.pending.iter().position(|slot| {
        invocations.get(slot.0).is_some_and(|item| {
            slot_availability(schedule, &item.isolation) == SlotAvailability::Ready
        })
    })?;
    let slot = schedule.pending.remove(position)?;
    let item = invocations.get(slot.0)?;
    schedule.active = ActiveRuns(schedule.active.0 + 1_usize);
    match &item.isolation {
        Isolation::Shared => {}
        Isolation::Locked(name) => {
            let _: bool = schedule.locks.insert(name.clone());
        }
        Isolation::Exclusive => schedule.exclusive = ExclusiveRun::Active,
    }
    Some(slot)
}

/// Releases the concurrency slot held by `isolation`.
fn release_slot(schedule: &mut BatchSchedule, isolation: &Isolation) {
    schedule.active = ActiveRuns(schedule.active.0.saturating_sub(1_usize));
    match isolation {
        Isolation::Shared => {}
        Isolation::Locked(name) => {
            let _: bool = schedule.locks.remove(name);
        }
        Isolation::Exclusive => schedule.exclusive = ExclusiveRun::Idle,
    }
}

/// Runs one scheduled invocation, emitting structured `progress` events on start and completion.
fn run_observed<F>(item: &ScheduledInvocation, run_one: &F) -> Completion
where
    F: Fn(&Invocation) -> Completion,
{
    let tool = &*item.tool.0;
    tracing::info!(target: PROGRESS_TARGET, phase = PHASE_START, tool);
    let started = Instant::now();
    let completion = run_one(&item.invocation);
    let secs = started.elapsed().as_secs_f64();
    match &completion.ending {
        Ending::Exited(ExitCode(0_i32)) => {
            tracing::info!(target: PROGRESS_TARGET, phase = PHASE_DONE, tool, secs, status = STATUS_OK);
        }
        Ending::Exited(ExitCode(code)) => {
            tracing::info!(target: PROGRESS_TARGET, phase = PHASE_DONE, tool, secs, exit_code = *code);
        }
        Ending::TimedOut => {
            tracing::info!(target: PROGRESS_TARGET, phase = PHASE_DONE, tool, secs, status = STATUS_TIMED_OUT);
        }
        Ending::Signalled => {
            tracing::info!(target: PROGRESS_TARGET, phase = PHASE_DONE, tool, secs, status = STATUS_SIGNALLED);
        }
        Ending::Unstartable(_) => {
            tracing::info!(target: PROGRESS_TARGET, phase = PHASE_DONE, tool, secs, status = STATUS_UNSTARTABLE);
        }
    }
    completion
}

/// Executes `batch` honoring `batch.jobs`, `lock`, and `exclusive`, returning completions in exact
/// `batch.invocations` order.
pub(super) fn execute_batch<F>(batch: &Batch, run_one: F) -> Completions
where
    F: Fn(&Invocation) -> Completion + Sync,
{
    let max_jobs = usize::try_from(batch.jobs.0)
        .unwrap_or(usize::MAX)
        .max(1_usize);
    if max_jobs <= 1_usize || batch.invocations.len() <= 1_usize {
        return Completions(
            batch
                .invocations
                .iter()
                .map(|item| run_observed(item, &run_one))
                .collect(),
        );
    }
    let state = Mutex::new(BatchSchedule {
        pending: (0_usize..batch.invocations.len()).map(SlotIndex).collect(),
        active: ActiveRuns::default(),
        exclusive: ExclusiveRun::default(),
        locks: BTreeSet::new(),
        results: vec![SlotOutcome::Pending; batch.invocations.len()],
    });
    let ready = Condvar::new();
    let workers = max_jobs.min(batch.invocations.len());
    std::thread::scope(|scope| {
        for _ in 0_usize..workers {
            drop(scope.spawn(|| {
                run_batch_worker(&batch.invocations, &state, &ready, &run_one);
            }));
        }
    });
    Completions(
        state
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
            .results
            .into_iter()
            .map(|outcome| match outcome {
                SlotOutcome::Completed(completion) => completion,
                SlotOutcome::Pending => unstartable(INCOMPLETE_BATCH_SLOT),
            })
            .collect(),
    )
}

/// Worker loop that claims compatible invocations from `state` until all work finishes.
fn run_batch_worker<F>(
    invocations: &[ScheduledInvocation],
    state: &Mutex<BatchSchedule>,
    ready: &Condvar,
    run_one: &F,
) where
    F: Fn(&Invocation) -> Completion + Sync,
{
    loop {
        let next = {
            let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if let Some(slot) = claim_slot(&mut guard, invocations) {
                    break Some(slot);
                }
                if guard.pending.is_empty() {
                    break None;
                }
                guard = ready.wait(guard).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let Some(slot) = next else {
            return;
        };
        let Some(item) = invocations.get(slot.0) else {
            return;
        };
        let outcome =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_observed(item, run_one)));
        match outcome {
            Ok(completion) => {
                let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
                release_slot(&mut guard, &item.isolation);
                if let Some(target) = guard.results.get_mut(slot.0) {
                    *target = SlotOutcome::Completed(completion);
                }
                drop(guard);
                ready.notify_all();
            }
            Err(payload) => {
                let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
                release_slot(&mut guard, &item.isolation);
                guard.pending.clear();
                drop(guard);
                ready.notify_all();
                std::panic::resume_unwind(payload);
            }
        }
    }
}

/// The program a tool names, found on `PATH` with each extension Windows runs a program by, in Windows' own order, as a
/// shell finds it: `std::process` looks in the system directories before `PATH`, where `bash` is WSL's and not the one
/// `PATH` names. A name with a directory or an extension, or one `PATH` does not hold, is left as it is.
#[cfg(windows)]
fn found(program: &Argument) -> std::path::PathBuf {
    let named = std::path::Path::new(&*program.0);
    if named.components().nth(1).is_some() || named.extension().is_some() {
        return named.to_path_buf();
    }
    // tastemaker-ignore[idiomatic.arch/no-env-reads]: the convention every shell shares for finding a program: the directories `PATH` lists
    let directories = std::env::var_os(PATH).unwrap_or_default();
    std::env::split_paths(&directories)
        .flat_map(|directory| {
            EXTENSIONS.iter().map(move |extension| {
                let mut file = named.as_os_str().to_owned();
                file.push(extension);
                directory.join(file)
            })
        })
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| named.to_path_buf())
}

/// The program a tool names: `std::process` finds it on `PATH`.
#[cfg(not(windows))]
fn found(program: &Argument) -> &std::path::Path {
    std::path::Path::new(&*program.0)
}

/// Reads up to `limit` bytes from `pipe` into a captured string, then discards any remaining bytes
/// until EOF so a chatty child process never blocks on a full pipe or fails with a broken pipe.
pub(super) fn drain_capped(mut pipe: impl std::io::Read, limit: Size) -> Captured {
    let mut buffer = Vec::new();
    // A pipe that fails mid-read keeps what it gave: the capture is what the tool was seen to write.
    drop(pipe.by_ref().take(limit.0).read_to_end(&mut buffer));
    // Discard any bytes past the cap so the child's write end drains to EOF cleanly.
    drop(std::io::copy(&mut pipe, &mut std::io::sink()));
    Captured(String::from_utf8_lossy(&buffer).into())
}

/// Drains a pipe into `into` on a thread of its own.
fn drain(
    pipe: Option<impl std::io::Read + Send + 'static>,
    into: Arc<Mutex<Captured>>,
) -> Option<std::thread::JoinHandle<()>> {
    let pipe = pipe?;
    Some(std::thread::spawn(move || {
        let captured = drain_capped(pipe, Size(MAX_OUTPUT.saturating_add(1)));
        *into.lock().unwrap_or_else(PoisonError::into_inner) = captured;
    }))
}

/// What a drained pipe captured, copied out from under its lock.
fn take(buffer: &Arc<Mutex<Captured>>) -> Captured {
    buffer
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}
