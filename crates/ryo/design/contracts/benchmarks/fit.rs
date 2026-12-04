//! Benchmark consumers use the SDK aliases and the same kit as their selected language.
use ryo::{linter as sdk, query};
use ryo_profile::outbound::instruments::{factory, interface::{InstrumentsPort, RunClocksPort}, types::TraceFile};
use std::{error::Error, io::Write, path::PathBuf, sync::Arc};

/// Findings 1 and 23, benchmark local/adapter.rs:80-87. Build the fallible pool once and pass a concrete store per arm.
fn verification(languages: sdk::Languages, retained: Option<PathBuf>) -> Result<sdk::Linter, Box<dyn Error>> {
    let kit = sdk::InstrumentsOff::new();
    let pool = sdk::WorkerPool::try_default(kit.clone())?;
    let report = sdk::report::node_counters_event();
    Ok(match retained {
        Some(path) => sdk::Linter::instrumented(languages, pool, sdk::cache::at_with(path, kit.clone()), kit, report),
        None => sdk::Linter::instrumented(languages, pool, sdk::cache::memory_with(kit.clone()), kit, report),
    })
}

/// Findings 1, 4, 9, replay.rs:189-216. Compose all nine on main, propagate link errors and print request refusals.
fn replay(requests: Vec<sdk::LintRequest>, out: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let kit = sdk::InstrumentsOff::new();
    let languages = sdk::Languages(vec![
        ryo_css::linked(kit.clone())?, ryo_go::linked(kit.clone())?, ryo_html::linked(kit.clone())?,
        ryo_json::linked(kit.clone())?, ryo_markdown::linked(kit.clone())?, ryo_python::linked(kit.clone())?,
        ryo_rust::linked(kit.clone())?, ryo_toml::linked(kit.clone())?, ryo_typescript::linked(kit.clone())?,
    ]);
    let report = sdk::report::check_session_line();
    let pool = sdk::WorkerPool::current_thread(kit.clone());
    let linter = sdk::Linter::instrumented(languages, pool, sdk::cache::memory_with(kit.clone()), kit, report.clone());
    for error in linter.lint(requests).into_iter().filter_map(Result::err) {
        writeln!(out, "{error}")?;
    }
    report.write(out)?;
    Ok(())
}

/// Findings 3 and 29, replay.rs:85-115. Two request keys can share a closed list independently of selected paths.
fn inventory(requests: &mut [sdk::LintRequest], selected: Arc<[sdk::FilePath]>, closed: Arc<[sdk::FilePath]>) {
    for request in requests {
        request.corpus = sdk::Corpus::Disk(sdk::CorpusListing::Listed(Arc::clone(&selected)));
        request.project_inputs = sdk::ProjectAuthorityInputs {
            repository: sdk::RepositorySource::Disk(request.root.clone()),
            inventory: sdk::ClosedInventory::Listed(Arc::clone(&closed)),
        };
    }
}

/// Finding 5, lint_image/main.rs:79-88. Preserve standalone and module bundle errors using SDK-only query views.
fn queries(name: &str, text: &str) -> Result<[query::RyoQlQuery; 2], query::QueryBundleError> {
    let module = query::QueryModuleSource::try_new(name.into(), text.into())?;
    let catalog = query::QueryModuleCatalog::try_new([module])?;
    Ok([query::RyoQlQuery::try_from(query::QueryView::from(text))?,
        query::RyoQlQuery::with_modules(name.into(), text.into(), &catalog)?])
}

/// Findings 14 and 24, lint_image/bin/vec.rs:9-15. Link configured Python with the shared kit and complete its trace.
fn diagnostic(target: ryo_python::settings::types::PythonTargetVersion, path: PathBuf,
                  requests: Vec<sdk::LintRequest>, out: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let kit = factory::on(TraceFile(path));
    let settings = ryo_python::settings::parser_settings::value::PythonParserSettings::new(target);
    let language = ryo_python::linked_with_settings(settings, kit.clone())?;
    let pool = sdk::WorkerPool::try_default(kit.clone())?;
    let report = sdk::report::check_session_line();
    let linter = sdk::Linter::instrumented(sdk::Languages(vec![language]), pool, sdk::cache::off(),
                                           kit.clone(), report.clone());
    let results = linter.lint(requests);
    report.write(out)?;
    writeln!(out, "{}", kit.clocks().0)?;
    for row in kit.lines().0 {
        writeln!(out, "{}", row.0)?;
    }
    kit.finish();
    for answer in results { answer?; }
    Ok(())
}

/// Finding 21, sdk/tests/validate_contract.rs:137-165. Compare accepted words in reported order and render refusals.
fn oracle(report: Result<query::ValidateReport, query::ValidateError>) -> Result<Vec<&'static str>, String> {
    report.map(|r| r.operators.into_iter().map(|name| query::operator_word(name).into()).collect())
        .map_err(|error| error.to_string())
}

/// M3.15 and M3.25, lint_image/main.rs:159-200. Construct a nonzero SDK span and round-trip host/limit numbers.
fn values() -> (sdk::Cell, i64, usize) {
    (sdk::Cell::Span(sdk::ByteSpan { start: 1_u32.into(), end: 3_u32.into() }),
     i64::from(sdk::HostNumber::from(-7_i64)), usize::from(query::RowLimit::from(20_usize)))
}

/// M1.55 and M3.20, SDK SIM201 oracle. Convert declarations from the Python connection before empty-language validate.
fn sim201(mut request: query::ValidateRequest) -> Result<query::ValidateReport, Box<dyn Error>> {
    let connection = ryo_python::linked(sdk::InstrumentsOff::new())?;
    request.named = connection.walk().named_declarations().iter().map(|decl| query::NamedRelationSchema {
        name: query::RelationName(<&str>::from(decl.name).into()),
        columns: decl.columns.iter().map(|col| query::ShapeColumn {
            name: sdk::ColumnName(<&str>::from(col.name).into()), kind: col.kind,
        }).collect(),
    }).collect();
    Ok(query::validate(&sdk::Languages(vec![]), request)?)
}

/// Finding 5, benchmark-owned rule loading. Both owned and borrowed blank inputs retain constructor diagnostics.
fn blank_queries() -> Result<[String; 2], &'static str> {
    let owned = query::RyoQlQuery::try_from(query::QueryText(" ".into()));
    let borrowed = query::RyoQlQuery::try_from(query::QueryView::from(" "));
    Ok([owned.err().ok_or("blank owned query accepted")?.to_string(),
        borrowed.err().ok_or("blank borrowed query accepted")?.to_string()])
}

/// Findings 21 and 26, SDK oracle. Preserve typed source attribution and both typed refusal payloads.
fn origin(error: query::ValidateError) -> query::Attribution {
    match error {
        query::ValidateError::Refused { error } | query::ValidateError::Uncompilable { error } => error.origin,
        query::ValidateError::UnknownKind { origin, .. } => origin,
    }
}

/// Finding 26, Ruff authored query fixture. Construct all three fields using only public SDK aliases.
fn observation(name: query::ObservationBindingName, columns: Vec<query::ObservationColumn>)
    -> query::BoundObservationInput {
    query::BoundObservationInput { name, columns, scope: query::StepScope::CrossFile }
}

/// Finding 1, lint_image/main.rs:143-148. Preserve the explicit nonzero concurrency at the image composition.
fn sized_pool(n: std::num::NonZeroUsize) -> sdk::WorkerPool {
    sdk::WorkerPool::from(sdk::Workers(n))
}

/// Findings 7 and 8, profile_tools/src/lib.rs:51-91. Preserve unavailable versus measured zero and the deadline.
fn observe(command: &benchmark_consumer::CommandLine, dir: &std::path::Path) -> std::io::Result<()> {
    use benchmark_consumer::{Deadline, LoadAverage, LoadReading, Observer, observe_before};
    let run = observe_before(command, Observer::Native, dir, Deadline::After(std::time::Duration::from_secs(2)))?;
    let zero = f64::from(LoadAverage::from(0.0));
    match run.load.after {
        LoadReading::Unavailable => Err(std::io::Error::other("load unavailable")),
        LoadReading::Measured(sample) => {
            if f64::from(sample) == zero { Ok(()) } else { Err(std::io::Error::other("nonzero load")) }
        }
    }
}

/// Finding 7, lint_image/main.rs:39-42. Give each provider its explicit/default input and a selected kit.
fn provider<K: ryo_measure::Instruments>(
    target: benchmark_consumer::ProviderTarget<'_>, kit: K,
    configured: impl FnOnce(query::QueryView<'_>, K) -> Result<sdk::LanguageConnection, sdk::FixedNamesError>,
) -> Result<sdk::LanguageConnection, sdk::FixedNamesError> {
    match target {
        benchmark_consumer::ProviderTarget::Default => ryo_python::linked(kit),
        benchmark_consumer::ProviderTarget::Explicit(view) => configured(view, kit),
    }
}
