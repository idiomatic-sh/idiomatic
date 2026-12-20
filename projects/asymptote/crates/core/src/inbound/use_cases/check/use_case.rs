//! The `check` use case: run each selected tool, read the accepted state, carry it
//! through git's renames, and judge the one against the other.

use std::collections::BTreeMap;

use super::errors::CheckError;
use super::interface::CheckUseCase;
use super::service;
use super::types::{
    Against, CheckMode, CheckPorts, CheckReport, CheckRequest, Concurrency, FailedFix, Fixing,
    ReadFile, SelectedTools, TargetSelection,
};
use crate::application::accepted_state::types::LockChanges;
use crate::domain::ratchet::types::Writing;
use crate::outbound::bmf::types::BmfText;
use crate::outbound::check_store::types::KeptReport;
use crate::outbound::junit::types::JunitText;
use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::types::{ChangedPaths, MatchedTargets, Targets};
use crate::outbound::sarif::types::{Reported, SarifText};
use crate::outbound::tools::types::{Batch, Completion, ExecutionTree, Invocation};
use asymptote_values::domain::inputs::constants::ROOT;
use asymptote_values::domain::judgement::service::{compare, verdict, with_perf};
use asymptote_values::domain::judgement::types::{Failure, Inventory, Run, Status};
use asymptote_values::domain::manifest::service::job_limit;
use asymptote_values::domain::manifest::types::{
    Fix, Jobs, Output, Pathspec, ProductRoot, Running, Tool,
};
use asymptote_values::domain::perf::service::{
    allowances, directions, higher_is_better, judge, rewritten,
};
use asymptote_values::domain::perf::types::{Measurement, PerfOutcome, Rewriting};
use asymptote_values::domain::renames::types::Head;
use asymptote_values::domain::reports::service::{completed, measured, recorded, unread};
use asymptote_values::domain::reports::types::{Report, Scanned};
use asymptote_values::domain::violations::service::{normalize, relative, within};
use asymptote_values::domain::violations::types::{
    Fingerprinted, Located, RepoPath, ToolId, Violation, Within,
};

/// `check`, over the ports the edge injects.
#[derive(Debug)]
pub struct CheckUseCaseImpl {
    /// The outside `check` reaches: the manifest, tools, readers, lock, sources, cache and git.
    ports: CheckPorts,
}

impl CheckUseCaseImpl {
    /// `check` over the ports the edge injects.
    #[must_use]
    pub const fn new(ports: CheckPorts) -> Self {
        Self { ports }
    }

    /// `reported` as a violation of `tool`: its path relative to the root, its fingerprint its tool's own or that of
    /// the line it is on.
    fn violation(
        &self,
        root: &ProductRoot,
        tool: &Tool,
        reported: Reported,
        read: &mut BTreeMap<RepoPath, Option<ReadFile>>,
    ) -> Violation {
        let path = relative(&reported.path, &normalize(&RepoPath(root.0.clone())));
        // A path that leads outside the product through a link is named by where it leads, so `up` refuses it.
        let path = match self.ports.sources.locate(&path) {
            Located::Outside(target) if within(&path) == Within::Inside => target,
            Located::Outside(_) | Located::Inside => path,
        };
        let fingerprint = match reported.fingerprint {
            Fingerprinted::Known(print) => Fingerprinted::Known(print),
            Fingerprinted::Unknown => {
                let entry = read.entry(path.clone()).or_insert_with(|| {
                    // ignore: idiomatic.arch/no-ok-on-result - a source that cannot be read leaves its finding's fingerprint unknown, which the lock matches by place
                    self.ports.sources.read(&path).ok().map(|text| ReadFile {
                        lines: self.ports.digest.lines(&text),
                    })
                });
                service::line_fingerprint(entry.as_ref(), reported.place, reported.supplied)
            }
        };
        Violation {
            path,
            place: reported.place,
            tool: tool.id.clone(),
            rule: reported.rule,
            level: reported.level,
            suppression: reported.suppression,
            message: reported.message,
            fingerprint,
        }
    }

    /// Reads a tool's `completion` into a [`Scanned`] result.
    fn interpret(
        &self,
        root: &ProductRoot,
        tool: &Tool,
        completion: Completion,
        read: &mut BTreeMap<RepoPath, Option<ReadFile>>,
    ) -> Scanned {
        let Completion {
            ending,
            stdout,
            stderr,
        } = completion;
        let failed = |cause| service::failed_scan(&tool.id, &stdout, &stderr, cause);
        let code = match service::ending_code(tool, ending, &stdout, &stderr) {
            Ok(code) => code,
            Err(cause) => return failed(cause),
        };
        let mut measurements: Vec<Measurement> = Vec::new();
        let (violations, inventory) = match tool.output {
            Output::ExitStatus if code.0 == 0_i32 => (Vec::new(), Inventory::Undeclared),
            Output::Bmf if code.0 == 0_i32 => match self.ports.bmf.read(&BmfText(stdout.0.clone()))
            {
                Ok(measured) => {
                    measurements = measured.0;
                    (Vec::new(), Inventory::Undeclared)
                }
                Err(error) => return service::unreadable_scan(&tool.id, &stdout, &stderr, &error),
            },
            Output::Sarif if code.0 < 2_i32 => {
                match self.ports.sarif.read(&SarifText(stdout.0.clone())) {
                    Ok(log) => (
                        log.results
                            .into_iter()
                            .map(|reported| self.violation(root, tool, reported, read))
                            .collect(),
                        log.inventory,
                    ),
                    Err(error) => {
                        return service::unreadable_scan(&tool.id, &stdout, &stderr, &error);
                    }
                }
            }
            Output::Junit => {
                let parsed = self.ports.junit.read(&JunitText(stdout.0.clone()));
                if let Some(cause) = service::junit_failure(root, code, &stderr, &stdout, parsed) {
                    return failed(cause);
                }
                (Vec::new(), Inventory::Undeclared)
            }
            Output::ExitStatus | Output::Sarif | Output::Bmf => {
                return failed(Failure::Exited {
                    code,
                    stderr: service::diagnostic_tail(tool.output, &stderr, &stdout),
                });
            }
        };
        completed(&tool.id, violations, inventory, measurements)
    }

    /// Resolves `against` into repository `ChangedPaths`, if any path filter applies.
    fn resolve_changes(
        &self,
        against: &Against,
        head: &Head,
    ) -> Result<Option<ChangedPaths>, CheckError> {
        match (against, head) {
            (Against::Lock, _) => Ok(None),
            (Against::Files(paths), _) => Ok(Some(ChangedPaths::Files(paths.clone()))),
            (Against::WorkingTree, _) => Ok(Some(ChangedPaths::WorkingTree)),
            (Against::Staged, _) => Ok(Some(ChangedPaths::Staged)),
            (Against::Since(revision), Head::Commit(tip)) => {
                let target = self.ports.repository.commit(revision)?;
                let merge_base = self.ports.repository.merge_base(tip, &target)?;
                Ok(Some(ChangedPaths::Commits {
                    merge_base,
                    head: tip.clone(),
                }))
            }
            (Against::Since(_), Head::Detached) => Err(CheckError::NoHead),
        }
    }

    /// Which tools' lock records changed across `diff`, when the lock directory moved in `diff` or the working tree.
    fn lock_changes(
        &self,
        diff: &ChangedPaths,
        mut touched: Running,
        lock_glob: &Pathspec,
        head: &Head,
        tools: &[Tool],
    ) -> Result<LockChanges, CheckError> {
        if touched == Running::Skips && matches!(diff, ChangedPaths::Commits { .. }) {
            let lock_only = Targets([lock_glob.clone()].into_iter().collect());
            if self
                .ports
                .repository
                .matching_target_paths(&ChangedPaths::WorkingTree, &lock_only)?
                .0
                .contains_key(lock_glob)
            {
                touched = Running::Runs;
            }
        }
        if touched == Running::Skips {
            return Ok(LockChanges::None);
        }
        let base = service::lock_base(diff, head);
        let changes = self
            .ports
            .accepted
            .changed_tools_since(&base, &higher_is_better(tools))?;
        if matches!(diff, ChangedPaths::Files(_)) && changes == LockChanges::None {
            return Ok(LockChanges::All);
        }
        Ok(changes)
    }

    /// Runs each of `tools`' fix commands first, when asked to, and answers the fixes that did not succeed: the check
    /// runs on over what they left, and still reports what stands.
    fn fix(&self, root: &ProductRoot, tools: &[Tool], fixing: Fixing) -> Vec<FailedFix> {
        tools
            .iter()
            .filter(|_| fixing == Fixing::Fix)
            .filter_map(|tool| {
                let Fix::Command(argv) = &tool.fix else {
                    return None;
                };
                let completion = self.ports.tools.run(&Invocation {
                    tree: ExecutionTree::Working,
                    argv: argv.clone(),
                    directory: root.clone(),
                    timeout: tool.timeout,
                });
                let failure = service::fix_failure(completion, tool.timeout)?;
                Some(FailedFix {
                    tool: tool.id.clone(),
                    failure,
                })
            })
            .collect()
    }

    /// Judges what `scanned` measured against the lock's perf records of the tools not `excluded`, and writes the
    /// records an improvement rewrites in one operation: the one place `check` writes the lock, and only a plain
    /// check writes it. A check that fixes, or that judges against a revision, leaves the lock as it is.
    fn perf(
        &self,
        scanned: &[Scanned],
        runs: &[Run],
        excluded: &[ToolId],
        tools: &[Tool],
        request: &CheckRequest,
    ) -> Result<PerfOutcome, CheckError> {
        let folded = self.ports.accepted.folded_with(&higher_is_better(tools))?;
        let ran: Vec<ToolId> = runs
            .iter()
            .filter(|run| run.status == Status::Completed)
            .map(|run| run.tool.clone())
            .collect();
        let records: Vec<_> = folded
            .perf
            .iter()
            .filter(|record| {
                service::allows_tool(&request.tools, excluded, &record.key.tool) == Running::Runs
            })
            .cloned()
            .collect();
        let mut perf = judge(
            &measured(scanned),
            &records,
            &ran,
            &allowances(tools),
            &directions(tools),
        );
        let improved = rewritten(&perf);
        if request.fixing == Fixing::Fix
            || request.against != Against::Lock
            || request.writing == Writing::DryRun
        {
            perf.rewriting = Rewriting::Withheld;
        } else if improved.is_empty() {
            // Nothing improved: the lock already holds every best.
        } else {
            let operation = service::perf_operation(folded.heads.clone(), improved);
            self.ports.lock.append(&operation)?;
        }
        Ok(perf)
    }

    /// Resolves matched target paths and lock changes once for both `CheckMode::Plan` and `CheckMode::Run`.
    fn resolve_selection(
        &self,
        tools: &[Tool],
        head: &Head,
        changes: Option<&ChangedPaths>,
        request: &CheckRequest,
    ) -> Result<TargetSelection, CheckError> {
        let Some(diff) = changes else {
            return Ok(TargetSelection {
                matched: MatchedTargets::default(),
                lock_changed: LockChanges::None,
            });
        };
        let lock_glob = self.ports.accepted.glob();
        let targets = service::targets(tools, request, &lock_glob);
        let matched = self
            .ports
            .repository
            .matching_target_paths(diff, &targets)?;
        let touched = if matched.0.contains_key(&lock_glob) {
            Running::Runs
        } else {
            Running::Skips
        };
        let lock_changed = self.lock_changes(diff, touched, &lock_glob, head, tools)?;
        Ok(TargetSelection {
            matched,
            lock_changed,
        })
    }
}

impl CheckUseCase for CheckUseCaseImpl {
    fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        let root = self.ports.manifest.find(&request.start)?;
        let manifest = self.ports.manifest.read(&root)?;
        let head = self.ports.repository.head()?;
        let changes = self.resolve_changes(&request.against, &head)?;
        let selection =
            self.resolve_selection(&manifest.tools, &head, changes.as_ref(), &request)?;
        if request.mode == CheckMode::Plan {
            let planned =
                service::plan_entries(&manifest.tools, &request, changes.as_ref(), &selection);
            return Ok(service::plan_report(root, request.against, planned));
        }
        let SelectedTools { tools, excluded } =
            service::select(&manifest.tools, &request, changes.as_ref(), &selection);
        let failed_fixes = self.fix(&root, &tools, request.fixing);
        let tree = if matches!(request.against, Against::Staged) {
            ExecutionTree::Staged
        } else {
            ExecutionTree::Working
        };
        let jobs = match request.jobs {
            Concurrency::Manifest => job_limit(manifest.jobs),
            Concurrency::Override(count) => Jobs(count.0.max(1_u32)),
        };
        let batch = Batch {
            invocations: tools
                .iter()
                .map(|tool| service::scheduled(&root, tree, tool))
                .collect(),
            jobs,
        };
        let mut read = BTreeMap::new();
        let scanned: Vec<Scanned> = tools
            .iter()
            .zip(self.ports.tools.run_batch(&batch).0)
            .map(|(tool, completion)| self.interpret(&root, tool, completion, &mut read))
            .collect();
        let violations: Vec<Violation> = scanned
            .iter()
            .flat_map(|scan| scan.violations.iter().cloned())
            .collect();
        let runs: Vec<Run> = scanned.iter().map(|scan| scan.run.clone()).collect();
        let answered = service::answered(&scanned);
        let mut accepted = self.ports.accepted.current(&head)?;
        accepted.retain(|rec| {
            service::allows_tool(&request.tools, &excluded, &rec.key.tool) == Running::Runs
        });
        let outcome = compare(&violations, &accepted, &runs);
        let perf = self.perf(&scanned, &runs, &excluded, &manifest.tools, &request)?;
        let verdict = with_perf(verdict(&runs, &outcome), &perf);
        if tree == ExecutionTree::Working {
            let mut stored = self.ports.store.load();
            let repo_files = match self.ports.repository.files(&[Pathspec(ROOT.into())]) {
                Ok(files) => files.0,
                Err(RepositoryError::NotARepository { .. }) => Vec::new(),
                Err(error) => return Err(error.into()),
            };
            let touched = service::touched_paths(repo_files, &violations, &accepted);
            let stats = self.ports.sources.stats(&touched);
            let digested = self
                .ports
                .sources
                .digests(&unread(&stored.recorded, &stats));
            stored.recorded = recorded(&stored.recorded, &stats, &digested.0);
            let kept = service::keeping(&stored.report, &manifest.tools, &tools, scanned);
            stored.report = KeptReport::Kept(std::sync::Arc::new(Report {
                head,
                scanned: kept,
            }));
            let _: Option<()> = self.ports.store.keep(&stored).ok(); // ignore: idiomatic.arch/no-ok-on-result - a check whose store cannot be saved still answers; the next one runs every tool
        }
        Ok(CheckReport {
            root,
            runs: answered,
            outcome,
            verdict,
            against: request.against,
            perf,
            failed_fixes,
            planned: Vec::new(),
        })
    }
}
