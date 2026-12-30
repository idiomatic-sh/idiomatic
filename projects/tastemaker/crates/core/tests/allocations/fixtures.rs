//! Shared harness and deterministic synthetic workloads for `tastemaker_core` DHAT allocation checks.

/// Synthetic architecture package definitions and 32-module workspace builders.
mod definitions;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use tastemaker_core::application::reporting::service::ReportingService;
use tastemaker_core::inbound::use_cases::check::types::{CheckRequest, Fixing};
use tastemaker_core::inbound::use_cases::check::use_case::{CheckPorts, CheckUseCaseImpl};
use tastemaker_core::inbound::use_cases::validate::types::ValidateRequest;
use tastemaker_core::inbound::use_cases::validate::use_case::{ValidatePorts, ValidateUseCaseImpl};
use tastemaker_core::outbound::analysis::{factory as analysis_factory, types::Memory};
use tastemaker_core::outbound::check_store::fixtures::fake::CheckStoreFake;
use tastemaker_core::outbound::check_store::types::Checked;
use tastemaker_core::outbound::digest::factory as digest_factory;
use tastemaker_core::outbound::manifest::factory as manifest_factory;
use tastemaker_core::outbound::matching::factory as matching_factory;
use tastemaker_core::outbound::packages::fixtures::fake::PackagesFake;
use tastemaker_core::outbound::repository::fixtures::fake::RepositoryFake;
use tastemaker_core::outbound::scheduler::fixtures::fake::SchedulerFake;
use tastemaker_core::outbound::templates::factory as templates_factory;
use tastemaker_core::outbound::validate_store::fixtures::fake::ValidateStoreFake;
use tastemaker_values::domain::files::types::MachinePath;
use tastemaker_values::domain::settings::types::{Build, Store};
use tastemaker_values::domain::writing::types::Writing;

/// Synthetic repository root used across all deterministic in-memory allocation workloads.
pub(crate) const REPO_ROOT: &str = "/fake";

/// Number of versioned definitions proved by the package (`placed-audit` rule and `part` spec with its owned templates).
pub(crate) const DEFINITION_COUNT: usize = 2_usize;

/// Expected findings produced by `check_cold` across the 32-module workspace:
/// - 10 `p/placed-audit` findings (`src/mod_00/README.md`..`src/mod_09/README.md`)
/// - 8 `p/part#closed` findings (every 4th module carries `stray.txt`, not placed by a template)
/// - 4 `p/part/errors#count` findings (every 8th module omits `errors.txt`)
/// - 4 `p/part/readme#template` findings (modules with `idx % 8 == 3` depart from the `readme` template text)
pub(crate) const EXPECTED_CHECK_FINDINGS: usize = 26_usize;

/// Mutable test-double handles cleared after a profiled run so retained heap stays bounded.
pub(crate) struct AllocationHarness {
    /// Composed `check` use case wired to real `ryo_inline`, `toml`, `globset`, `blake3`, and `minijinja`.
    check: CheckUseCaseImpl,
    /// Composed `validate` use case wired to real `ryo_inline`, `toml`, `globset`, `blake3`, and `minijinja`.
    validate: ValidateUseCaseImpl,
    /// Shared repository fake whose read logs and scratch trees are cleared after measurement.
    repository: Arc<RepositoryFake>,
    /// Shared scenario-fixture repository fake whose scratch trees and counter are reset after measurement.
    fixtures_repo: Arc<RepositoryFake>,
    /// Shared packages fake whose read/listing logs are cleared after measurement.
    packages: Arc<PackagesFake>,
    /// Shared check store fake cleared after measurement.
    check_store: Arc<CheckStoreFake>,
    /// Shared validation proof store fake cleared when resetting cold validation state.
    validate_store: Arc<ValidateStoreFake>,
}

impl AllocationHarness {
    /// Returns the composed `check` use case.
    pub(crate) const fn check(&self) -> &CheckUseCaseImpl {
        &self.check
    }

    /// Returns the composed `validate` use case.
    pub(crate) const fn validate(&self) -> &ValidateUseCaseImpl {
        &self.validate
    }

    /// Releases allocations pushed into observation logs and check store during a profiled run.
    pub(crate) fn reset_ephemeral_sinks(&self) {
        for repo in [&self.repository, &self.fixtures_repo] {
            let mut repo_reads = repo
                .reads
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            repo_reads.clear();
            repo_reads.shrink_to_fit();
            drop(repo_reads);

            let mut scratches = repo
                .scratches
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            scratches.clear();
            drop(scratches);

            let mut dirs = repo
                .directories
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            dirs.clear();
            drop(dirs);

            repo.scratched.store(0_usize, Ordering::SeqCst);
        }

        let mut pkg_reads = self
            .packages
            .read
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        pkg_reads.clear();
        pkg_reads.shrink_to_fit();
        drop(pkg_reads);

        let mut pkg_listed = self
            .packages
            .listed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        pkg_listed.clear();
        pkg_listed.shrink_to_fit();
        drop(pkg_listed);

        let mut pkg_held = self
            .packages
            .held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        pkg_held.clear();
        drop(pkg_held);

        *self
            .check_store
            .checks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Checked::default();
    }

    /// Clears stored validation proofs in addition to ephemeral logs.
    pub(crate) fn reset_all_sinks(&self) {
        self.reset_ephemeral_sinks();
        let mut proofs = self
            .validate_store
            .tables
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        proofs.clear();
        proofs.shrink_to_fit();
    }
}

/// Builds an [`AllocationHarness`] using single-threaded inline Ryo analysis and real domain adapters.
pub(crate) fn build_harness() -> AllocationHarness {
    let repository = Arc::new(definitions::build_repository());
    let fixtures_repo = Arc::new(RepositoryFake::default());
    let packages = Arc::new(definitions::build_package());
    let check_store = Arc::new(CheckStoreFake::default());
    let validate_store = Arc::new(ValidateStoreFake::default());
    let scheduler = Arc::new(SchedulerFake);
    let matching = Arc::new(matching_factory::globset());
    let digest = Arc::new(digest_factory::blake3());
    let manifest = Arc::new(manifest_factory::toml());
    let templates = Arc::new(templates_factory::minijinja());
    let analysis = Arc::new(analysis_factory::ryo_inline(
        ryo::query::LanguageRegistrations::new().into_bundle(),
        Memory::Machine,
    ));

    let check_scheduler = Arc::clone(&scheduler);
    let check_matching = Arc::clone(&matching);
    let check_digest = Arc::clone(&digest);
    let check_reporting = Arc::new(ReportingService::new(
        check_scheduler,
        check_matching,
        check_digest,
    ));
    let validate_scheduler = Arc::clone(&scheduler);
    let validate_matching = Arc::clone(&matching);
    let validate_digest = Arc::clone(&digest);
    let validate_reporting = Arc::new(ReportingService::new(
        validate_scheduler,
        validate_matching,
        validate_digest,
    ));
    let settings = Store {
        directory: MachinePath(format!("{REPO_ROOT}/.tastemaker_cache").into()),
        build: Build("dhat-alloc".into()),
        writing: Writing::Write,
    };

    let check_repo = Arc::clone(&repository);
    let check_manifest = Arc::clone(&manifest);
    let check_packages = Arc::clone(&packages);
    let check_analysis = Arc::clone(&analysis);
    let check_counting = Arc::clone(&analysis);
    let check_answers = Arc::clone(&check_store);
    let check_proofs = Arc::clone(&validate_store);
    let check_digest_port = Arc::clone(&digest);
    let check_matching_port = Arc::clone(&matching);
    let check_templates = Arc::clone(&templates);
    let check = CheckUseCaseImpl::new(CheckPorts {
        reporting: check_reporting,
        repository: check_repo,
        manifest: check_manifest,
        packages: check_packages,
        analysis: check_analysis,
        counting: check_counting,
        store: check_answers,
        proofs: check_proofs,
        digest: check_digest_port,
        matching: check_matching_port,
        templates: check_templates,
    });

    let validate_repo = Arc::clone(&repository);
    let validate_fixtures = Arc::clone(&fixtures_repo);
    let validate_packages = Arc::clone(&packages);
    let validate_proofs = Arc::clone(&validate_store);
    let validate = ValidateUseCaseImpl::new(ValidatePorts {
        scheduler,
        reporting: validate_reporting,
        repository: validate_repo,
        fixtures: validate_fixtures,
        settings,
        manifest,
        packages: validate_packages,
        analysis,
        store: validate_proofs,
        digest,
        matching,
        templates,
    });

    AllocationHarness {
        check,
        validate,
        repository,
        fixtures_repo,
        packages,
        check_store,
        validate_store,
    }
}

/// Plain full-workspace check request against [`REPO_ROOT`].
pub(crate) fn check_request() -> CheckRequest {
    CheckRequest {
        start: MachinePath(REPO_ROOT.into()),
        within: Vec::new(),
        rules: Vec::new(),
        fixing: Fixing::Report,
        writing: Writing::DryRun,
    }
}

/// Plain full-workspace validate request against [`REPO_ROOT`].
pub(crate) fn validate_request() -> ValidateRequest {
    ValidateRequest {
        start: MachinePath(REPO_ROOT.into()),
        only: Vec::new(),
    }
}
