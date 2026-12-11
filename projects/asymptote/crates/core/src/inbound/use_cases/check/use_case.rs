//! The `check` use case: run each selected tool, read the accepted state, carry it
//! through git's renames, and judge the one against the other.

use std::collections::BTreeMap;

use super::errors::CheckError;
use super::interface::CheckUseCase;
use super::service;
use super::types::{
    Against, CheckMode, CheckPorts, CheckReport, CheckRequest, FailedFix, Fixing, ReadFile,
    SelectedTools,
};
use crate::application::accepted_state::types::LockChanges;
use crate::domain::ratchet::types::Writing;
use crate::outbound::bmf::types::BmfText;
use crate::outbound::check_store::types::KeptReport;
use crate::outbound::junit::types::JunitText;
use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::types::{ChangedPaths, MatchedTargets, Targets};
use crate::outbound::sarif::types::{Reported, SarifText};
use crate::outbound::tools::types::{Completion, ExecutionTree, Invocation};
use asymptote_values::domain::inputs::constants::ROOT;
use asymptote_values::domain::judgement::service::{compare, verdict, with_perf};
use asymptote_values::domain::judgement::types::{Failure, Inventory, Run, Status};
use asymptote_values::domain::manifest::types::{
    Fix, Output, Pathspec, ProductRoot, Running, Tool,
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

    /// Runs `tool` and reads what it says.
    fn scan(
        &self,
        root: &ProductRoot,
        tree: ExecutionTree,
        tool: &Tool,
        read: &mut BTreeMap<RepoPath, Option<ReadFile>>,
    ) -> Scanned {
        let Completion {
            ending,
            stdout,
            stderr,
        } = self.ports.tools.run(&Invocation {
            tree,
            argv: tool.run.clone(),
            directory: root.clone(),
            timeout: tool.timeout,
        });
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
                .matching_targets(&ChangedPaths::WorkingTree, &lock_only)?
                .0
                .contains(lock_glob)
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

    /// Resolves `CheckMode::Plan` without running tools or writing locks.
    fn plan(
        &self,
        root: ProductRoot,
        tools: &[Tool],
        head: &Head,
        changes: Option<&ChangedPaths>,
        request: CheckRequest,
    ) -> Result<CheckReport, CheckError> {
        let mut matched = MatchedTargets::default();
        let lock_changed = if let Some(diff) = changes {
            let lock_glob = self.ports.accepted.glob();
            let targets = service::targets(tools, &request, &lock_glob);
            let repo = &self.ports.repository;
            matched = repo.matching_target_paths(diff, &targets)?;
            let touched = matched
                .0
                .get(&lock_glob)
                .map_or(Running::Skips, |_| Running::Runs);
            self.lock_changes(diff, touched, &lock_glob, head, tools)?
        } else {
            LockChanges::None
        };
        let planned = service::plan_entries(tools, &request, changes, &matched, &lock_changed);
        Ok(service::plan_report(root, request.against, planned))
    }
}

impl CheckUseCase for CheckUseCaseImpl {
    fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        let root = self.ports.manifest.find(&request.start)?;
        let manifest = self.ports.manifest.read(&root)?;
        let head = self.ports.repository.head()?;
        let changes = self.resolve_changes(&request.against, &head)?;
        if request.mode == CheckMode::Plan {
            return self.plan(root, &manifest.tools, &head, changes.as_ref(), request);
        }
        let lock_glob = self.ports.accepted.glob();
        let (matched_set, lock_changed) = if let Some(diff) = &changes {
            let targets = service::targets(&manifest.tools, &request, &lock_glob);
            let matched = self.ports.repository.matching_targets(diff, &targets)?;
            let touched = matched
                .0
                .get(&lock_glob)
                .map_or(Running::Skips, |_| Running::Runs);
            let delta = self.lock_changes(diff, touched, &lock_glob, &head, &manifest.tools)?;
            (matched, delta)
        } else {
            (Targets::default(), LockChanges::None)
        };
        let SelectedTools { tools, excluded } = service::select(
            &manifest.tools,
            &request,
            changes.as_ref(),
            &matched_set,
            &lock_changed,
        );
        let failed_fixes = self.fix(&root, &tools, request.fixing);
        let mut read = BTreeMap::<RepoPath, Option<ReadFile>>::new();
        let tree = if matches!(request.against, Against::Staged) {
            ExecutionTree::Staged
        } else {
            ExecutionTree::Working
        };
        let scanned: Vec<Scanned> = tools
            .iter()
            .map(|tool| self.scan(&root, tree, tool, &mut read))
            .collect();
        let violations: Vec<Violation> = scanned
            .iter()
            .flat_map(|item| item.violations.iter().cloned())
            .collect();
        let runs: Vec<Run> = scanned.iter().map(|item| item.run.clone()).collect();
        let answered = service::answered(&scanned);
        let mut accepted = self.ports.accepted.current(&head)?;
        accepted.retain(|record| {
            service::allows_tool(&request.tools, &excluded, &record.key.tool) == Running::Runs
        });
        let outcome = compare(&violations, &accepted, &runs);
        let perf = self.perf(&scanned, &runs, &excluded, &manifest.tools, &request)?;
        let verdict = with_perf(verdict(&runs, &outcome), &perf);
        if !matches!(request.against, Against::Staged) {
            let mut stored = self.ports.store.load();
            let repo_files = match self.ports.repository.files(&[Pathspec(ROOT.into())]) {
                Ok(files) => files.0,
                Err(RepositoryError::NotARepository { .. }) => Vec::new(),
                Err(error) => return Err(error.into()),
            };
            let touched = service::touched_paths(repo_files, &violations, &accepted);
            let sources = &self.ports.sources;
            let stats = sources.stats(&touched);
            let digested = sources.digests(&unread(&stored.recorded, &stats));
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
