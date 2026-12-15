//! Replay frozen Django inputs and measure the public per-element operations.
mod suites;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use std::io::{self, Write as _};
use std::process::{Command, Stdio};
use suites::catalog::BASE_INPUTS;
/// All measured method IDs expected from the Divan run.
const SUBJECTS: &[&str] = &[
    "catalog_name",
    "catalog_columns",
    "catalog_kinds",
    "catalog_number_of",
    "catalog_all",
    "catalog_column_name",
    "catalog_relation_of",
    "catalog_kind",
    "catalog_relation_named",
    "catalog_column_named",
    "catalog_host_cell_kind",
    "form_scope_of",
    "form_key_columns",
    "form_fact_form",
    "form_tree_reading",
    "form_is_key",
    "form_effective_extent",
    "form_covers_own_tree_for",
    "description_class_of",
    "description_folder_of",
    "description_needs_notes",
    "description_promise_of",
    "description_provenance_of",
    "description_vocabulary_of",
    "cells_to_bits",
    "cells_from_bits",
    "cells_node_id",
    "cells_diagnostic_id",
    "cells_node_file",
    "cells_node_position",
    "cells_location",
    "terms_words_of",
    "terms_owner_of",
    "terms_symbol_meaning",
    "terms_is_term",
    "terms_unknown_symbol",
    "terms_term_symbol",
    "terms_reason_name",
    "terms_declared_terms",
];
/// Register each named method at both growth sizes.
macro_rules! bench {
    ($suite:ident,$name:ident) => {
        #[divan::bench(args = [u32::from(BASE_INPUTS),4*u32::from(BASE_INPUTS)])]
        fn $name(bencher: divan::Bencher<'_, '_>, size: u32) {
            suites::$suite::$name(bencher, size);
        }
    };
}
bench!(catalog, catalog_name);
bench!(catalog, catalog_columns);
bench!(catalog, catalog_kinds);
bench!(catalog, catalog_number_of);
bench!(catalog, catalog_all);
bench!(catalog, catalog_column_name);
bench!(catalog, catalog_relation_of);
bench!(catalog, catalog_kind);
bench!(catalog, catalog_relation_named);
bench!(catalog, catalog_column_named);
bench!(catalog, catalog_host_cell_kind);
bench!(form, form_scope_of);
bench!(form, form_key_columns);
bench!(form, form_fact_form);
bench!(form, form_tree_reading);
bench!(form, form_is_key);
bench!(form, form_effective_extent);
bench!(form, form_covers_own_tree_for);
bench!(description, description_class_of);
bench!(description, description_folder_of);
bench!(description, description_needs_notes);
bench!(description, description_promise_of);
bench!(description, description_provenance_of);
bench!(description, description_vocabulary_of);
bench!(cells, cells_to_bits);
bench!(cells, cells_from_bits);
bench!(cells, cells_node_id);
bench!(cells, cells_diagnostic_id);
bench!(cells, cells_node_file);
bench!(cells, cells_node_position);
bench!(cells, cells_location);
bench!(terms, terms_words_of);
bench!(terms, terms_owner_of);
bench!(terms, terms_symbol_meaning);
bench!(terms, terms_is_term);
bench!(terms, terms_unknown_symbol);
bench!(terms, terms_term_symbol);
bench!(terms, terms_reason_name);
bench!(terms, terms_declared_terms);
/// Run every selected replay across the standard four-corpus matrix and check all independent observations.
fn replay() -> Result<(), ryo_replay::ReplayError> {
    let mut suite = ryo_replay::Suite::from_env(io::stdout())?;
    let subject_dir = suites::catalog::subject_dir();
    suite.run_corpus_matrix::<suites::catalog::CatalogReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::cells::CellsReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::description::DescriptionReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::form::FormReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::row_writer::RowWriterReplay>(&subject_dir)?;
    suite.run_corpus_matrix::<suites::terms::TermsReplay>(&subject_dir)?;
    let project = ryo_replay::Capture::manifest(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/project/typed-dependency"),
    );
    suite.run::<suites::form::EncodeReplay>(&project)?;
    suite.run::<suites::form::ProjectReplay>(&project)?;
    suite.run::<suites::form::PartialReplay>(&project)?;
    let schemas = ryo_replay::Capture::manifest(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/schemas/bind"),
    );
    suite.run_with::<suites::catalog::ResolveReplay, _>(&schemas, |kit| {
        ryo_relations::factory::new(kit.at_point(suites::catalog::ResolveReplay::POINT))
    })?;
    suite.run_with::<suites::description::ColumnsReplay, _>(&schemas, |kit| {
        let catalog =
            ryo_relations::factory::new(kit.at_point(suites::description::ColumnsReplay::POINT));
        let reader = catalog.description();
        (catalog, reader)
    })?;
    let vocabulary = ryo_replay::Capture::manifest(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/terms/closed-vocabularies"),
    );
    suite.run_with::<suites::terms::DispatchReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(suites::terms::DispatchReplay::POINT)).terms()
    })?;
    suite.run_with::<suites::terms::DeclarationReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(suites::terms::DeclarationReplay::POINT)).terms()
    })?;
    suite.run_with::<suites::terms::ParameterReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(suites::terms::ParameterReplay::POINT)).terms()
    })?;
    suite.run_with::<suites::terms::ValueReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(suites::terms::ValueReplay::POINT)).terms()
    })?;
    suite.run_with::<suites::terms::MappingReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(suites::terms::MappingReplay::POINT)).terms()
    })?;
    suite.run_with::<suites::terms::DependencyReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(suites::terms::DependencyReplay::POINT)).terms()
    })?;
    suite.run_with::<suites::terms::OriginReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(suites::terms::OriginReplay::POINT)).terms()
    })?;
    suite.finish()
}
/// Use the dev runner's common parser to price the existing N/4N growth checks.
fn divan_report(program: &std::path::Path, samples: u32) -> io::Result<String> {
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

/// Print both the original Divan table and its per-element costs.
fn growth(samples: u32) -> io::Result<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(SUBJECTS, &table, u32::from(BASE_INPUTS), &mut output)
}

/// Package classifications introduced by the refactor.
const NEW_SUBJECTS: &[&str] = &["form_tree_reading"];

/// Subjects with a real build-139 operation. Tree-reading classification is new in this package.
fn comparable_subjects() -> Vec<&'static str> {
    SUBJECTS
        .iter()
        .copied()
        .filter(|subject| !NEW_SUBJECTS.contains(subject))
        .collect()
}

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args()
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
        [flag, reference] if flag == "--compare-growth" => {
            let program = std::env::current_exe()?.canonicalize()?;
            let reference = std::path::Path::new(reference).canonicalize()?;
            if reference == program {
                return Err(io::Error::other("choose a separate reference bench"));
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
                &comparable_subjects(),
                NEW_SUBJECTS,
                u32::from(BASE_INPUTS),
                &reference,
                &program,
                &receipt,
            )?;
        }
        [flag, ..] if flag == "--compare-growth" || flag.starts_with("--compare-growth=") => {
            return Err(io::Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(io::Error::other);
            let measurements = growth(3);
            cases.and(measurements)?;
        }
        _ => replay().map_err(io::Error::other)?,
    }
    Ok(())
}
