//! Replay frozen Django inputs and measure the public per-element operations.
use divan::Divan;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::io::{Error, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::catalog::{BASE_INPUTS, CatalogReplay, ResolveReplay};
use suites::cells::CellsReplay;
use suites::description::{ColumnsReplay, DescriptionReplay};
use suites::form::{EncodeReplay, FormReplay, PartialReplay, ProjectReplay};
use suites::row_writer::RowWriterReplay;
use suites::terms::{
    DeclarationReplay, DependencyReplay, DispatchReplay, MappingReplay, OriginReplay,
    ParameterReplay, TermsReplay, ValueReplay,
};
mod suites;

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
fn replay() -> Result<(), ReplayError> {
    let mut suite = Suite::from_env(io::stdout())?;
    let subject_dir = suites::catalog::subject_dir();
    suite.run_corpus_matrix_with::<CatalogReplay, _>(&subject_dir, |kit| {
        ryo_relations::factory::new(kit)
    })?;
    suite.run_corpus_matrix_with::<CellsReplay, _>(&subject_dir, |kit| {
        ryo_relations::factory::new(kit).cells()
    })?;
    suite.run_corpus_matrix_with::<DescriptionReplay, _>(&subject_dir, |kit| {
        ryo_relations::factory::new(kit).description()
    })?;
    suite.run_corpus_matrix_with::<FormReplay, _>(&subject_dir, |kit| {
        ryo_relations::factory::new(kit)
    })?;
    suite.run_corpus_matrix_with::<RowWriterReplay, _>(&subject_dir, |kit| {
        ryo_relations::factory::new(kit).cells()
    })?;
    suite.run_corpus_matrix_with::<TermsReplay, _>(&subject_dir, |kit| {
        ryo_relations::factory::new(kit).terms()
    })?;
    let project = Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project/typed-dependency"),
    );
    suite.run_with::<EncodeReplay, _>(&project, |kit| {
        ryo_relations::factory::new(kit.at_point(EncodeReplay::POINT)).cells()
    })?;
    suite.run_with::<ProjectReplay, _>(&project, |kit| {
        ryo_relations::factory::new(kit.at_batch_point(ProjectReplay::POINT)).form()
    })?;
    suite.run_with::<PartialReplay, _>(&project, |kit| {
        let catalog = ryo_relations::factory::new(kit.at_point(PartialReplay::POINT));
        (catalog.row_writer(), catalog.cells())
    })?;
    let schemas = Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/schemas/bind"),
    );
    suite.run_with::<ResolveReplay, _>(&schemas, |kit| {
        ryo_relations::factory::new(kit.at_point(ResolveReplay::POINT))
    })?;
    suite.run_with::<ColumnsReplay, _>(&schemas, |kit| {
        let catalog = ryo_relations::factory::new(kit.at_point(ColumnsReplay::POINT));
        let reader = catalog.description();
        (catalog, reader)
    })?;
    let vocabulary = Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/terms/closed-vocabularies"),
    );
    suite.run_with::<DispatchReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(DispatchReplay::POINT)).terms()
    })?;
    suite.run_with::<DeclarationReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(DeclarationReplay::POINT)).terms()
    })?;
    suite.run_with::<ParameterReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(ParameterReplay::POINT)).terms()
    })?;
    suite.run_with::<ValueReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(ValueReplay::POINT)).terms()
    })?;
    suite.run_with::<MappingReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(MappingReplay::POINT)).terms()
    })?;
    suite.run_with::<DependencyReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(DependencyReplay::POINT)).terms()
    })?;
    suite.run_with::<OriginReplay, _>(&vocabulary, |kit| {
        ryo_relations::factory::new(kit.at_point(OriginReplay::POINT)).terms()
    })?;
    suite.finish()
}
/// Use the dev runner's common parser to price the existing N/4N growth checks.
fn divan_report(program: &Path, samples: u32) -> IoResult<String> {
    let child = Command::new(program)
        .arg("--divan-samples")
        .arg(samples.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !child.status.success() {
        return Err(Error::other(format!(
            "{} failed: {}",
            program.display(),
            child.status
        )));
    }
    String::from_utf8(child.stdout).map_err(Error::other)
}

/// Print both the original Divan table and its per-element costs.
fn growth(samples: u32) -> IoResult<()> {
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

fn main() -> IoResult<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            Divan::default()
                .sample_count(count.parse::<u32>().map_err(Error::other)?)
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
            let reference = Path::new(reference).canonicalize()?;
            if reference == program {
                return Err(Error::other("choose a separate reference bench"));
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
            return Err(Error::other(
                "--compare-growth needs one reference bench path",
            ));
        }
        [flag, count] if flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(Error::other);
            let measurements = growth(3);
            cases.and(measurements)?;
        }
        _ => replay().map_err(Error::other)?,
    }
    Ok(())
}
