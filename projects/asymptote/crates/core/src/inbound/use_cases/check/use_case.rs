//! The `check` use case: run each selected tool, read the accepted state, carry it
//! through git's renames, and judge the one against the other.

use std::collections::BTreeMap;

use super::errors::CheckError;
use super::interface::CheckUseCase;
use super::types::{
    Against, CheckPorts, CheckReport, CheckRequest, FailedFix, Fixing, ReadFile, SelectedTools,
};
use crate::application::accepted_state::types::LockChanges;
use crate::outbound::bmf::types::BmfText;
use crate::outbound::check_store::types::KeptReport;
use crate::outbound::junit::types::JunitText;
use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::types::{ChangedPaths, Targets};
use crate::outbound::sarif::types::{Reported, SarifText};
use crate::outbound::tools::types::{Completion, Ending, ExecutionTree, Invocation};
use asymptote_values::domain::inputs::constants::ROOT;
use asymptote_values::domain::judgement::service::{compare, tail, verdict, with_perf};
use asymptote_values::domain::judgement::types::{
    Code, Failure, Inventory, Problem, Run, Status, Tail,
};
use asymptote_values::domain::manifest::constants::MANIFEST;
use asymptote_values::domain::manifest::types::{Fix, Output, Pathspec, ProductRoot, Tool};
use asymptote_values::domain::operations::constants::LOCK_SEGMENT;
use asymptote_values::domain::operations::types::Operation;
use asymptote_values::domain::perf::service::{
    allowances, directions, higher_is_better, judge, rewritten,
};
use asymptote_values::domain::perf::types::{Measurement, PerfOutcome, Rewriting};
use asymptote_values::domain::renames::types::Head;
use asymptote_values::domain::reports::service::{completed, failed, measured, recorded, unread};
use asymptote_values::domain::reports::types::{
    DiagnosticText, FailureOutput, Report, Scanned, Stamped,
};
use asymptote_values::domain::violations::service::{anchor, normalize, relative, within};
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
            Fingerprinted::Unknown => read
                .entry(path.clone())
                .or_insert_with(|| {
                    // ignore: idiomatic.arch/no-ok-on-result - a source that cannot be read leaves its finding's fingerprint unknown, which the lock matches by place
                    self.ports.sources.read(&path).ok().map(|text| ReadFile {
                        lines: self.ports.digest.lines(&text),
                    })
                })
                .as_ref()
                .and_then(|file| {
                    let index = usize::try_from(anchor(reported.place).0)
                        .ok()? // ignore: idiomatic.arch/no-ok-on-result - a line number past what usize holds is no line of the file, so the finding has no line to fingerprint
                        .checked_sub(1)?;
                    file.lines.0.get(index).copied()
                })
                .map_or(reported.supplied, Fingerprinted::Known),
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
        let completion = self.ports.tools.run(&Invocation {
            tree,
            argv: tool.run.clone(),
            directory: root.clone(),
            timeout: tool.timeout,
        });
        let Completion {
            ending,
            stdout,
            stderr,
        } = completion;
        let failed = |failure| Scanned {
            failure_output: FailureOutput::Captured {
                stdout: DiagnosticText(stdout.0.clone()),
                stderr: DiagnosticText(stderr.0.clone()),
                inputs: Stamped::Unstamped,
            },
            ..failed(&tool.id, failure)
        };
        let code = match ending {
            Ending::Exited(code) => code.0,
            Ending::Signalled => {
                return failed(Failure::Signalled {
                    stderr: super::service::diagnostic_tail(tool.output, &stderr, &stdout),
                });
            }
            Ending::TimedOut => {
                return failed(Failure::TimedOut {
                    after: tool.timeout,
                });
            }
            Ending::Unstartable(problem) => {
                return failed(Failure::Unstartable(Problem(problem.0)));
            }
        };
        let mut measurements: Vec<Measurement> = Vec::new();
        let (violations, inventory) = match tool.output {
            Output::ExitStatus if code == 0_i32 => (Vec::new(), Inventory::Undeclared),
            Output::Bmf if code == 0_i32 => match self.ports.bmf.read(&BmfText(stdout.0.clone())) {
                Ok(measured) => {
                    measurements = measured.0;
                    (Vec::new(), Inventory::Undeclared)
                }
                Err(error) => {
                    return failed(Failure::Unreadable {
                        problem: Problem(error.to_string().into()),
                        stderr: tail(&Tail(stderr.0.clone())),
                    });
                }
            },
            Output::Sarif if code < 2_i32 => {
                match self.ports.sarif.read(&SarifText(stdout.0.clone())) {
                    Ok(log) => {
                        let violations = log
                            .results
                            .into_iter()
                            .map(|reported| self.violation(root, tool, reported, read))
                            .collect();
                        (violations, log.inventory)
                    }
                    Err(error) => {
                        return failed(Failure::Unreadable {
                            problem: Problem(error.to_string().into()),
                            stderr: tail(&Tail(stderr.0.clone())),
                        });
                    }
                }
            }
            Output::Junit => {
                let parsed = self.ports.junit.read(&JunitText(stdout.0.clone()));
                if let Some(cause) =
                    super::service::junit_failure(root, Code(code), &stderr, &stdout, parsed)
                {
                    return failed(cause);
                }
                (Vec::new(), Inventory::Undeclared)
            }
            Output::ExitStatus | Output::Sarif | Output::Bmf => {
                return failed(Failure::Exited {
                    code: Code(code),
                    stderr: super::service::diagnostic_tail(tool.output, &stderr, &stdout),
                });
            }
        };
        completed(&tool.id, violations, inventory, measurements)
    }

    /// Which tools' lock records changed across `diff`, when the lock directory moved in `diff` or the working tree.
    fn lock_changes(
        &self,
        diff: &ChangedPaths,
        matched: &Targets,
        lock_glob: &Pathspec,
        head: &Head,
        tools: &[Tool],
    ) -> Result<LockChanges, CheckError> {
        let mut touched = matched.0.contains(lock_glob);
        if !touched && matches!(diff, ChangedPaths::Commits { .. }) {
            let lock_only = Targets([lock_glob.clone()].into_iter().collect());
            let worktree = self
                .ports
                .repository
                .matching_targets(&ChangedPaths::WorkingTree, &lock_only)?;
            touched = worktree.0.contains(lock_glob);
        }
        if !touched {
            return Ok(LockChanges::None);
        }
        let base = match diff {
            ChangedPaths::Commits { merge_base, .. } => Head::Commit(merge_base.clone()),
            ChangedPaths::WorkingTree | ChangedPaths::Staged | ChangedPaths::Files(_) => {
                head.clone()
            }
        };
        let higher = higher_is_better(tools);
        let changes = self.ports.accepted.changed_tools_since(&base, &higher)?;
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
                let failure = super::service::fix_failure(completion, tool.timeout)?;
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
            .filter(|record| !excluded.contains(&record.key.tool))
            .cloned()
            .collect();
        let allowed = allowances(tools);
        let oriented = directions(tools);
        let mut perf = judge(&measured(scanned), &records, &ran, &allowed, &oriented);
        let improved = rewritten(&perf);
        if request.fixing == Fixing::Fix || request.against != Against::Lock {
            perf.rewriting = Rewriting::Withheld;
        } else if improved.is_empty() {
            // Nothing improved: the lock already holds every best.
        } else {
            self.ports.lock.append(&Operation {
                parents: folded.heads.clone(),
                covers: Vec::new(),
                accepted: Vec::new(),
                removed: Vec::new(),
                perf: improved,
                perf_removed: Vec::new(),
            })?;
        }
        Ok(perf)
    }
}

impl CheckUseCase for CheckUseCaseImpl {
    fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        let root = self.ports.manifest.find(&request.start)?;
        let manifest = self.ports.manifest.read(&root)?;
        let head = self.ports.repository.head()?;
        let changes = match (&request.against, &head) {
            (Against::Lock, _) => None,
            (Against::Files(paths), _) => Some(ChangedPaths::Files(paths.clone())),
            (Against::WorkingTree, _) => Some(ChangedPaths::WorkingTree),
            (Against::Staged, _) => Some(ChangedPaths::Staged),
            (Against::Since(revision), Head::Commit(tip)) => {
                let against = self.ports.repository.commit(revision)?;
                let merge_base = self.ports.repository.merge_base(tip, &against)?;
                Some(ChangedPaths::Commits {
                    merge_base,
                    head: tip.clone(),
                })
            }
            (Against::Since(_), Head::Detached) => return Err(CheckError::NoHead),
        };
        let (matched, lock_changed) = if let Some(diff) = &changes {
            let lock_glob = self.ports.accepted.glob();
            let mut targets = super::service::targets(&manifest.tools, &request.groups);
            let _inserted = targets.0.insert(lock_glob.clone());
            let matched = self.ports.repository.matching_targets(diff, &targets)?;
            let lock_changed =
                self.lock_changes(diff, &matched, &lock_glob, &head, &manifest.tools)?;
            (matched, lock_changed)
        } else {
            (Targets::default(), LockChanges::None)
        };
        let SelectedTools { tools, excluded } = super::service::select(
            &manifest.tools,
            &request.groups,
            changes.as_ref(),
            &matched,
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
        let answered = super::service::answered(&scanned);
        let mut accepted = self.ports.accepted.current(&head)?;
        accepted.retain(|record| !excluded.contains(&record.key.tool));
        let outcome = compare(&violations, &accepted, &runs);
        let perf = self.perf(&scanned, &runs, &excluded, &manifest.tools, &request)?;
        let verdict = with_perf(verdict(&runs, &outcome), &perf);
        if !matches!(request.against, Against::Staged) {
            let mut stored = self.ports.store.load();
            // Capture the files supporting the current judgement, including a perf result with no source locations.
            // A future up or down verifies this snapshot before it writes the lock.
            let mut touched = match self.ports.repository.files(&[Pathspec(ROOT.into())]) {
                Ok(files) => files.0,
                Err(RepositoryError::NotARepository { .. }) => Vec::new(),
                Err(error) => return Err(error.into()),
            };
            touched.retain(|path| !path.0.split('/').any(|part| part == LOCK_SEGMENT));
            touched.extend(violations.iter().map(|finding| finding.path.clone()));
            touched.extend(accepted.iter().map(|record| record.key.path.clone()));
            touched.push(RepoPath(MANIFEST.into()));
            touched.sort_unstable();
            touched.dedup();
            let sources = &self.ports.sources;
            let stats = sources.stats(&touched);
            let digested = sources.digests(&unread(&stored.recorded, &stats));
            stored.recorded = recorded(&stored.recorded, &stats, &digested.0);
            // Current failures and completions determine which records a later up or down may change.
            let kept = super::service::keeping(&stored.report, &manifest.tools, &tools, scanned);
            stored.report = KeptReport::Kept(std::sync::Arc::new(Report {
                head,
                scanned: kept,
            }));
            // Reporting this verdict is possible even when persisting it fails.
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
        })
    }
}
