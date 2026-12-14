//! Replay multi-corpus query validation and measure `validate` growth at two input sizes.

#![expect(
    clippy::inline_modules,
    reason = "hex-replays places bench case modules directly under benches/inbound/use_cases and benches/outbound"
)]

mod inbound {
    //! Inbound use-case replay modules.
    pub(crate) mod use_cases {
        //! Colocated use-case replay modules.
        pub(crate) mod validate;
    }
}

mod outbound {
    //! Outbound port adapter replay modules.
    pub(crate) mod check;
    pub(crate) mod judge;
}

use inbound::use_cases::validate::{
    CorpusLanguage, SingleValidationReplay, ValidateReplay, check_service, lower_service,
};
use outbound::check::{CheckReplay, DeclarationReplay};
use outbound::judge::JudgeReplay;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use instrumentation::Off;
use ryo_relations::{KindVocabularies, KindVocabulary, KindWord, LanguageName};
use ryo_replay::ReplayError;
use ryo_ryoql::{QueryView, RyoQlQuery};
use ryo_validate::ValidateRequest;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::service::ValidationLanguagesService;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidatePorts, ValidateUseCaseImpl};
use ryo_validate::outbound::check::factory::ryoql as check_adapter;
use ryo_validate::outbound::judge::factory::plan as judge_adapter;
use std::hint::black_box;

/// Distinct syntax kinds populated for paired N/4N growth benchmarks.
const GROWTH_KINDS: &[&str] = &[
    "function_item",
    "struct_item",
    "enum_item",
    "trait_item",
    "impl_item",
    "call_expression",
    "field_expression",
    "let_declaration",
];

/// Measure [`ValidateUseCaseImpl::validate`] across `size` distinct queries for paired N/4N growth.
fn validate_growth(bencher: divan::Bencher<'_, '_>, size: u16) -> Result<(), ReplayError> {
    let mut template_requests = Vec::with_capacity(usize::from(size));
    for index in 0..usize::from(size) {
        let kind = GROWTH_KINDS
            .get(index % GROWTH_KINDS.len())
            .copied()
            .ok_or_else(|| ReplayError::new("GROWTH_KINDS is non-empty"))?;
        let source = format!(
            "let nodes_{index} = select id, kind from \"syntax-tree\" where kind = \"{kind}\";\nemit nodes_{index} subject id key(id);",
        );
        let query = RyoQlQuery::try_from(QueryView::from(source.as_str()))
            .map_err(|error| ReplayError::new(error.to_string()))?;
        template_requests.push(ValidateRequest {
            observations: Vec::new(),
            text: query,
            named: Vec::new(),
            hosted: Vec::new(),
        });
    }
    let kinds = KindVocabularies(vec![KindVocabulary {
        language: LanguageName::from(String::from("growth")),
        kinds: GROWTH_KINDS
            .iter()
            .map(|word| KindWord::from((*word).to_owned()))
            .collect(),
        fields: Vec::new(),
        fixed: Vec::new(),
    }]);
    let validator = ValidateUseCaseImpl::<ValidatePorts<_, _, _, _>>::new(
        check_adapter(check_service(), Off),
        judge_adapter(lower_service(), Off),
        ValidationLanguagesService::new(CorpusLanguage::new(kinds, &[]), Off),
        Off,
    );
    bencher
        .with_inputs(|| template_requests.clone())
        .bench_local_values(|requests| {
            for request in requests {
                let verdict = validator.validate(black_box(request));
                drop(black_box(verdict));
            }
        });
    Ok(())
}

/// Base iteration count for paired Divan growth benchmarks; large size is `4 * BASE_INPUTS`.
const BASE_INPUTS: u16 = 4;

/// Locate the multi-corpus replay subject directory.
fn subject_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/validate")
}

/// Public operations measured in Divan growth benchmarks.
const SUBJECTS: &[&str] = &["validate"];

/// Measure `ValidateUseCase::validate` at `BASE_INPUTS` and `4 * BASE_INPUTS`.
#[divan::bench(args = [BASE_INPUTS, 4_u16 * BASE_INPUTS])]
fn validate(bencher: divan::Bencher<'_, '_>, size: u16) {
    let measured = validate_growth(bencher, size);
    assert!(
        measured.is_ok(),
        "could not measure validate at {size} inputs"
    );
}

/// Run all validate replay cases across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let dir = subject_dir();
    let mut suite = ryo_replay::Suite::from_env(io::stdout())?;
    suite.run_corpus_matrix::<DeclarationReplay>(&dir)?;
    suite.run_corpus_matrix::<SingleValidationReplay>(&dir)?;
    suite.run_corpus_matrix::<ValidateReplay<ryo_replay::RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<CheckReplay<ryo_replay::RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<CheckReplay<ryo_replay::RecordingKit, true>>(&dir)?;
    suite.run_corpus_matrix::<JudgeReplay<ryo_replay::RecordingKit>>(&dir)?;
    suite.run_corpus_matrix::<JudgeReplay<ryo_replay::RecordingKit, true>>(&dir)?;
    suite.finish()
}

/// Run the Divan growth kernel in a child process and return its formatted table.
fn divan_report(program: &Path, samples: u32) -> io::Result<String> {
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

/// Print both the Divan table and its normalized per-input growth report.
fn growth(samples: u32) -> io::Result<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, u32::from(BASE_INPUTS), &mut output)
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args()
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
        [flag, count] if flag == "--growth" || flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(io::Error::other);
            let measurements = growth(3_u32);
            cases.and(measurements)?;
        }
        _ => replay().map_err(io::Error::other)?,
    }
    Ok(())
}
