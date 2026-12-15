//! Form regression cases.
use super::schema::{EncodedEntry, TypedEntry};
use crate::catalog::interface::CatalogServicePort as _;
use crate::catalog::{
    schema::FilesystemLineCountRow,
    types::{Expansions, FactForm, NodeExtent, Relation, TreeCoverage},
};
use crate::cells;
use crate::cells::types::FileId;
use crate::form::interface::FormServicePort;
use crate::row_writer;
use crate::row_writer::interface::RowWriterServicePort;
use crate::row_writer::types::{Missing, PartialReport, ReportScope, ReportText};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::CellWord;
use std::sync::Mutex;

#[test]
fn embedded_coverage_depends_on_language_expansions() {
    let catalog = crate::catalog::service_test::catalog(Off);
    assert_eq!(
        catalog.effective_extent(NodeExtent::Embedded, Expansions::Excluded),
        NodeExtent::Own
    );
    assert_eq!(
        catalog.covers_own_tree_for(Relation::SemanticSyntax, Expansions::Excluded),
        TreeCoverage::OwnTree
    );
    assert_eq!(
        catalog.covers_own_tree_for(Relation::SemanticSyntax, Expansions::Included),
        TreeCoverage::NotOwnTree
    );
    assert_eq!(
        catalog.covers_own_tree_for(Relation::Function, Expansions::Excluded),
        TreeCoverage::NotOwnTree
    );
}

/// Each item's declared form determines its two effective coverage answers.
#[test]
fn own_tree_coverage_matches_every_declared_form_and_expansion() {
    let catalog = crate::catalog::service_test::catalog(Off);
    for &relation in catalog.all() {
        for expansions in [Expansions::Included, Expansions::Excluded] {
            let expected = match catalog.fact_form(relation) {
                FactForm::NodeTable(extent)
                    if catalog.effective_extent(extent, expansions) == NodeExtent::Own =>
                {
                    TreeCoverage::OwnTree
                }
                FactForm::NodeTable(_) | FactForm::Filled { .. } => TreeCoverage::NotOwnTree,
            };
            assert_eq!(catalog.covers_own_tree_for(relation, expansions), expected);
        }
    }
}

#[test]
fn relation_row_checks_reject_reordering_extra_cells_and_short_rows() {
    let expected = [1_u64, 2].map(CellWord::from);
    crate::cases::words(&expected, &expected);
    for invalid in [vec![2_u64, 1], vec![1, 2, 3], vec![1]] {
        let observed = invalid.into_iter().map(CellWord::from).collect::<Vec<_>>();
        let _failure = std::panic::catch_unwind(|| crate::cases::words(&observed, &expected))
            .expect_err("must reject a different cell sequence");
    }
}

fn batch() -> [TypedEntry<'static>; 4] {
    [
        TypedEntry::Partial {
            relation: Relation::FilesystemLineCount,
            scope: ReportScope::Project,
            report: "missing".into(),
            missing: Missing::Kind("generated".into()),
        },
        TypedEntry::FilesystemLineCount(FilesystemLineCountRow {
            path: 4_u32.into(),
            lines: 19_i64.into(),
        }),
        TypedEntry::Partial {
            relation: Relation::FilesystemLineCount,
            scope: ReportScope::File(FileId::from(4)),
            report: "short".into(),
            missing: Missing::Any,
        },
        TypedEntry::FilesystemLineCount(FilesystemLineCountRow {
            path: 8_u32.into(),
            lines: 9_i64.into(),
        }),
    ]
}

fn expected() -> Vec<EncodedEntry<'static>> {
    vec![
        EncodedEntry::Partial(
            Relation::FilesystemLineCount,
            PartialReport::Project("missing".into(), Missing::Kind("generated".into())),
        ),
        EncodedEntry::FilesystemLineCount([4_u64, 19].map(CellWord::from)),
        EncodedEntry::Partial(
            Relation::FilesystemLineCount,
            PartialReport::File(FileId::from(4), "short".into(), Missing::Any),
        ),
        EncodedEntry::FilesystemLineCount([8_u64, 9].map(CellWord::from)),
    ]
}

fn check(service: &impl FormServicePort) {
    assert_eq!(
        service.project_rows(batch()).collect::<Vec<_>>(),
        expected()
    );
}

#[test]
fn typed_batches_preserve_partial_scope_and_row_order() {
    let kit = Recorder::default();
    check(&super::factory::new(
        cells::factory::new(kit.clone()),
        row_writer::factory::new(kit.clone()),
        kit.clone(),
    ));
    let snapshot = kit.snapshot().expect("batch completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["relations.row_writer.partial"].calls, 2);
    assert_eq!(points.len(), 3);
    assert_eq!(points["relations.cells.encode-row"].calls, 2);
    assert_eq!(points["relations.form.project"].calls, 4);
}

#[test]
fn projection_charges_only_pulled_entries_and_closes_before_the_consumer_runs() {
    let kit = Recorder::default();
    let worker = crate::catalog::service_test::catalog(kit.clone()).form();
    let mut output = worker.project_rows(batch());
    let initial = kit
        .snapshot()
        .expect("constructing an iterator starts no work");
    assert!(
        initial
            .threads
            .values()
            .all(|thread| thread.points.is_empty())
    );
    assert_eq!(output.next(), Some(expected()[0]));
    let first = kit.snapshot().expect("the consumer runs outside the span");
    let points = &first.threads[&std::thread::current().id()].points;
    assert_eq!(points["relations.form.project"].calls, 1);
    assert_eq!(output.next(), Some(expected()[1]));
    let second = kit.snapshot().expect("the next span is also closed");
    assert_eq!(
        second.threads[&std::thread::current().id()].points["relations.form.project"].calls,
        2
    );
}

#[test]
fn stopping_a_drain_preserves_unread_input_and_closes_the_span() {
    let kit = Recorder::default();
    let form = crate::catalog::service_test::catalog(kit.clone()).form();
    let mut entries = batch().into_iter();
    let wanted = expected();
    assert_eq!(form.project_rows(&mut entries).next(), Some(wanted[0]));
    let snapshot = kit
        .snapshot()
        .expect("dropping the iterator closes the batch");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["relations.row_writer.partial"].calls, 1);
    assert_eq!(points["relations.form.project"].calls, 1);
    assert!(!points.contains_key("relations.cells.encode-row"));
    assert_eq!(
        form.project_rows(&mut entries).collect::<Vec<_>>(),
        wanted[1..]
    );
    assert_eq!(form.project_rows(&mut entries).next(), None);
    let completed = kit.snapshot().expect("all drains finished");
    let totals = &completed.threads[&std::thread::current().id()].points;
    assert_eq!(totals["relations.row_writer.partial"].calls, 2);
    assert_eq!(totals["relations.form.project"].calls, 4);
    assert_eq!(totals["relations.cells.encode-row"].calls, 2);
}

#[derive(Clone)]
struct ObservedDelivery<'a>(&'a Mutex<Vec<ReportScope>>);
impl RowWriterServicePort for ObservedDelivery<'_> {
    fn deliver<'a>(
        &self,
        scope: ReportScope,
        report: ReportText<'a>,
        missing: Missing,
    ) -> PartialReport<'a> {
        self.0.lock().expect("scope log").push(scope);
        match scope {
            ReportScope::Project => PartialReport::Project(report, missing),
            ReportScope::File(file) => PartialReport::File(file, report, missing),
        }
    }
}

#[test]
fn projection_uses_the_selected_delivery_for_both_report_scopes() {
    let scopes = Mutex::default();
    check(&super::factory::new(
        cells::factory::new(Off),
        ObservedDelivery(&scopes),
        Off,
    ));
    assert_eq!(
        scopes.into_inner().expect("scope log"),
        [ReportScope::Project, ReportScope::File(FileId::from(4))]
    );
}
