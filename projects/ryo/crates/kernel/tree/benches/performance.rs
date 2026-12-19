//! Replay the pinned walker’s observations through each production tree service.
use divan::{Bencher, Divan};
use io::{Error, Result as IoResult};
use ryo_replay::{RecordingKit, ReplayError, Suite, benches as paired};
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_reports::interface::TreeReportsServicePort as _;
use std::io;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use suites::locate::LocateReplay;
use suites::numbering::{NumberingReplay, PostingsReplay};
use suites::tree_lookup::OffsetReplay;
use suites::tree_read::{IndexesReplay, RootsReplay};
use suites::tree_text::{PropertyReplay, TextReplay};
use suites::tree_write::{PresentReplay, WalkReplay};
use suites::trees::EmptyReplay;
#[path = "../tests/support/tree_write/factory.rs"]
mod factory;

mod suites;

/// Verify each of the independently recorded logical operations across the standard four-corpus matrix.
fn replay() -> Result<(), ReplayError> {
    let mut suite = Suite::from_env(io::stdout())?;
    let subject_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tree_write");
    suite.run_corpus_matrix_with::<WalkReplay, _>(&subject_dir, factory::trees)?;
    suite.run_corpus_matrix_with::<IndexesReplay, _>(&subject_dir, factory::trees)?;
    suite.run_corpus_matrix_with::<TextReplay, _>(&subject_dir, factory::trees)?;
    suite.run_corpus_matrix_with::<NumberingReplay, _>(&subject_dir, factory::trees)?;
    suite.run_corpus_matrix_with::<LocateReplay, _>(&subject_dir, factory::trees)?;
    suite.run_corpus_matrix_with::<RootsReplay, _>(&subject_dir, |kit: RecordingKit| {
        factory::trees(kit.at_point("tree.read.attached_roots"))
    })?;
    suite.run_corpus_matrix_with::<OffsetReplay, _>(&subject_dir, |kit: RecordingKit| {
        factory::trees(kit.at_point("tree.read.offset_index"))
    })?;
    suite.run_corpus_matrix_with::<PostingsReplay, _>(&subject_dir, |kit: RecordingKit| {
        factory::trees(kit.at_point("tree.numbering.postings"))
    })?;
    suite.run_corpus_matrix_with::<PresentReplay, _>(&subject_dir, |kit: RecordingKit| {
        factory::trees(kit.at_point("tree.write.present"))
    })?;
    suite.run_corpus_matrix_with::<PropertyReplay, _>(&subject_dir, |kit: RecordingKit| {
        factory::trees(kit.at_point("tree.text.property"))
    })?;
    suite.run_corpus_matrix_with::<EmptyReplay, _>(&subject_dir, |kit: RecordingKit| {
        factory::trees(kit.at_point("tree.trees.empty"))
    })?;
    suite.finish()
}

/// Number of calls in the smaller growth workload.
const SIZE: u32 = 256;
/// Closed inventory of paired tree measurements.
const OPERATIONS: [&str; 41] = [
    "tree/write",
    "tree/read",
    "tree_read/children_of",
    "tree_read/child_rows",
    "tree_read/attached_roots",
    "tree_read/element_count",
    "tree_read/field_of",
    "tree_read/ids_of_field",
    "tree_read/ids_of_kind",
    "tree_read/kind_of",
    "tree_read/node_count",
    "tree_read/parent_of",
    "tree_read/span_of",
    "tree_read/subtree_end_of",
    "tree_read/ending_at",
    "tree_read/form_of",
    "tree_read/implied_of",
    "tree_read/kinds_present",
    "tree_read/own_end",
    "tree_read/starting_at",
    "tree_read/ordinal_of",
    "tree_read/acceptance_of",
    "tree_read/decoded_of",
    "tree_read/diagnostics",
    "tree_read/embedded_segments",
    "tree_read/property_of",
    "tree_read/syntax_error_count",
    "tree_write/enter_node",
    "tree_write/enter_implied_node",
    "tree_write/enter_unlocated_node",
    "tree_write/leave_node",
    "tree_write/token",
    "tree_write/decoded_token",
    "tree_write/node_property",
    "tree_write/node_property_fmt",
    "tree_write/diagnose",
    "tree_write/diagnose_with_metadata",
    "tree_write/set_syntax_acceptance",
    "tree_write/embed",
    "locate/place_of",
    "locate/next_file",
];

/// Measure tree write.
#[divan::bench(name="tree/write",args=[SIZE,4*SIZE])]
fn tree_write(bench: Bencher<'_, '_>, size: u32) {
    let mut tree = suites::tree_write::token_tree(size);
    bench.bench_local(|| {
        suites::tree_write::write_tokens(&mut tree, size);
        let _tree = std::hint::black_box(&tree);
    });
}

/// Measure tree read.
#[divan::bench(name="tree/read",args=[SIZE,4*SIZE])]
fn tree_read(bench: Bencher<'_, '_>, size: u32) {
    let tree = suites::tree_write::token_tree(size);
    bench.bench_local(|| {
        for index in 0..size {
            let id = index.into();
            let kind = tree.kind_of(id);
            let _answers = std::hint::black_box((
                kind,
                tree.parent_of(id),
                tree.field_of(id),
                tree.span_of(id),
                tree.children_of(id),
                tree.ids_of_kind(kind),
                tree.decoded_of(id),
            ));
        }
    });
}

/// Register each operation under the same identity used by the frozen reference.
macro_rules! registered {
    ($name:literal, $entry:ident, $suite:ident::$operation:ident) => {
        #[doc = concat!("Measure `", $name, "`.")]
        #[divan::bench(name = $name, args = [SIZE, 4 * SIZE])]
        fn $entry(bench: Bencher<'_, '_>, size: u32) {
            suites::$suite::$operation(bench, size);
        }
    };
}
registered!(
    "tree_read/children_of",
    tree_read_children_of,
    tree_read::children_of
);
registered!(
    "tree_read/child_rows",
    tree_read_child_rows,
    tree_read::child_rows
);
registered!(
    "tree_read/attached_roots",
    tree_read_attached_roots,
    tree_read::attached_roots
);
registered!(
    "tree_read/element_count",
    tree_read_element_count,
    tree_read::element_count
);
registered!(
    "tree_read/field_of",
    tree_read_field_of,
    tree_read::field_of
);
registered!(
    "tree_read/ids_of_field",
    tree_read_ids_of_field,
    tree_read::ids_of_field
);
registered!(
    "tree_read/ids_of_kind",
    tree_read_ids_of_kind,
    tree_read::ids_of_kind
);
registered!("tree_read/kind_of", tree_read_kind_of, tree_read::kind_of);
registered!(
    "tree_read/node_count",
    tree_read_node_count,
    tree_read::node_count
);
registered!(
    "tree_read/parent_of",
    tree_read_parent_of,
    tree_read::parent_of
);
registered!("tree_read/span_of", tree_read_span_of, tree_read::span_of);
registered!(
    "tree_read/subtree_end_of",
    tree_read_subtree_end_of,
    tree_read::subtree_end_of
);
registered!(
    "tree_read/ending_at",
    tree_read_ending_at,
    tree_read::ending_at
);
registered!("tree_read/form_of", tree_read_form_of, tree_read::form_of);
registered!(
    "tree_read/implied_of",
    tree_read_implied_of,
    tree_read::implied_of
);
registered!(
    "tree_read/kinds_present",
    tree_read_kinds_present,
    tree_read::kinds_present
);
registered!("tree_read/own_end", tree_read_own_end, tree_read::own_end);
registered!(
    "tree_read/starting_at",
    tree_read_starting_at,
    tree_read::starting_at
);
registered!(
    "tree_read/ordinal_of",
    tree_read_ordinal_of,
    tree_read::ordinal_of
);
registered!(
    "tree_read/acceptance_of",
    tree_read_acceptance_of,
    tree_read::acceptance_of
);
registered!(
    "tree_read/decoded_of",
    tree_read_decoded_of,
    tree_read::decoded_of
);
registered!(
    "tree_read/diagnostics",
    tree_read_diagnostics,
    tree_read::diagnostics
);
registered!(
    "tree_read/embedded_segments",
    tree_read_embedded_segments,
    tree_read::embedded_segments
);
registered!(
    "tree_read/property_of",
    tree_read_property_of,
    tree_read::property_of
);
registered!(
    "tree_read/syntax_error_count",
    tree_read_syntax_error_count,
    tree_read::syntax_error_count
);
registered!(
    "tree_write/enter_node",
    tree_write_enter_node,
    tree_write::enter_node
);
registered!(
    "tree_write/enter_implied_node",
    tree_write_enter_implied_node,
    tree_write::enter_implied_node
);
registered!(
    "tree_write/enter_unlocated_node",
    tree_write_enter_unlocated_node,
    tree_write::enter_unlocated_node
);
registered!(
    "tree_write/leave_node",
    tree_write_leave_node,
    tree_write::leave_node
);
registered!("tree_write/token", tree_write_token, tree_write::token);
registered!(
    "tree_write/decoded_token",
    tree_write_decoded_token,
    tree_write::decoded_token
);
registered!(
    "tree_write/node_property",
    tree_write_node_property,
    tree_write::node_property
);
registered!(
    "tree_write/node_property_fmt",
    tree_write_node_property_fmt,
    tree_write::node_property_fmt
);
registered!(
    "tree_write/diagnose",
    tree_write_diagnose,
    tree_write::diagnose
);
registered!(
    "tree_write/diagnose_with_metadata",
    tree_write_diagnose_with_metadata,
    tree_write::diagnose_with_metadata
);
registered!(
    "tree_write/set_syntax_acceptance",
    tree_write_set_syntax_acceptance,
    tree_write::set_syntax_acceptance
);
registered!("tree_write/embed", tree_write_embed, tree_write::embed);
registered!("locate/place_of", locate_place_of, locate::place_of);
registered!("locate/next_file", locate_next_file, locate::next_file);
/// Run the unmodified native Divan command and retain its complete output.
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
fn measure(samples: u32) -> IoResult<()> {
    let table = divan_report(&std::env::current_exe()?, samples)?;
    let mut output = io::stdout().lock();
    output.write_all(table.as_bytes())?;
    ryo_replay::report::write(&OPERATIONS, &table, SIZE, &mut output)
}

/// Run the paired report by default and leave Divan’s other options available.
fn main() -> IoResult<()> {
    let args: Vec<_> = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect();
    match args.as_slice() {
        [flag, count] if flag == "--divan-samples" => {
            let samples = count.parse::<u32>().map_err(Error::other)?;
            Divan::default().sample_count(samples).run_benches();
        }
        [flag] if flag == "--stock-worker" => {
            paired::worker::run(
                &OPERATIONS,
                SIZE,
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
            let receipt = paired::comparison::receipt_directory()?;
            writeln!(
                io::stdout(),
                "Native observation directory: {}",
                receipt.display()
            )?;
            paired::comparison::compare_reference(
                &OPERATIONS,
                SIZE,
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
            measure(count.parse::<u32>().map_err(Error::other)?)?;
        }
        [] => {
            let cases = replay().map_err(Error::other);
            let measurements = measure(3);
            cases.and(measurements)?;
        }
        _ if ryo_replay::selected_from_args(&args) => {
            replay().map_err(Error::other)?;
        }
        _ => divan::main(),
    }
    Ok(())
}
