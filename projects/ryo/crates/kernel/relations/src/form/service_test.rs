//! Form regression cases.
use crate::{
    CatalogService,
    catalog::interface::Catalog as _,
    catalog::types::{Expansions, NodeExtent, Relation, TreeCoverage},
};

#[test]
fn embedded_coverage_depends_on_language_expansions() {
    assert_eq!(
        CatalogService.effective_extent(NodeExtent::Embedded, Expansions::Excluded),
        NodeExtent::Own
    );
    assert_eq!(
        CatalogService.covers_own_tree_for(Relation::SemanticSyntax, Expansions::Excluded),
        TreeCoverage::OwnTree
    );
    assert_eq!(
        CatalogService.covers_own_tree_for(Relation::SemanticSyntax, Expansions::Included),
        TreeCoverage::NotOwnTree
    );
    assert_eq!(
        CatalogService.covers_own_tree_for(Relation::Function, Expansions::Excluded),
        TreeCoverage::NotOwnTree
    );
}

/// Each item's declared form determines its two effective coverage answers.
#[test]
fn own_tree_coverage_matches_every_declared_form_and_expansion() {
    use crate::{
        CatalogService,
        catalog::interface::Catalog as _,
        catalog::types::{Expansions, FactForm, NodeExtent, TreeCoverage},
    };
    for &relation in CatalogService.all() {
        for expansions in [Expansions::Included, Expansions::Excluded] {
            let expected = match CatalogService.fact_form(relation) {
                FactForm::NodeTable(extent)
                    if CatalogService.effective_extent(extent, expansions) == NodeExtent::Own =>
                {
                    TreeCoverage::OwnTree
                }
                FactForm::NodeTable(_) | FactForm::Filled { .. } => TreeCoverage::NotOwnTree,
            };
            assert_eq!(
                CatalogService.covers_own_tree_for(relation, expansions),
                expected
            );
        }
    }
}

#[test]
fn relation_row_checks_reject_reordering_extra_cells_and_short_rows() {
    let expected = [1_u64, 2].map(ryo_table::table::types::CellWord::from);
    crate::cases::words(&expected, &expected);
    for invalid in [vec![2_u64, 1], vec![1, 2, 3], vec![1]] {
        let observed = invalid
            .into_iter()
            .map(ryo_table::table::types::CellWord::from)
            .collect::<Vec<_>>();
        let _failure = std::panic::catch_unwind(|| crate::cases::words(&observed, &expected))
            .expect_err("must reject a different cell sequence");
    }
}

use super::service::FormService;
use crate::catalog::types::FilesystemLineCountRow;
use crate::cells::service::RowEncoder;
use crate::form::interface::{EncodedRows, ProjectRows as _, TypedBatch};
use crate::row_writer::types::ReportScope;
use crate::{
    cells::types::FileId,
    row_writer::interface::{RowWriter, Rows},
    row_writer::types::{Missing, ReportText},
};
struct Batch;
impl TypedBatch for Batch {
    fn drain(&mut self, out: &mut impl RowWriter) {
        Rows::<FilesystemLineCountRow>::partial(
            out,
            "missing".into(),
            Missing::Kind("generated".into()),
        );
        out.write(FilesystemLineCountRow {
            path: 4_u32.into(),
            lines: 19_i64.into(),
        });
        Rows::<FilesystemLineCountRow>::partial_at(
            out,
            FileId::from(4),
            "short".into(),
            Missing::Any,
        );
        out.write(FilesystemLineCountRow {
            path: 8_u32.into(),
            lines: 9_i64.into(),
        });
    }
}
#[derive(Default)]
struct Sink(Vec<String>);
impl EncodedRows for Sink {
    fn words(&mut self, relation: Relation, words: &[ryo_table::table::types::CellWord]) {
        assert_eq!(relation, Relation::FilesystemLineCount);
        self.0.push(format!(
            "{:?}",
            words.iter().copied().map(u64::from).collect::<Vec<_>>()
        ));
    }
    fn report(
        &mut self,
        relation: Relation,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    ) {
        assert_eq!(relation, Relation::FilesystemLineCount);
        let file = match scope {
            ReportScope::Project => {
                assert_eq!(missing, Missing::Kind("generated".into()));
                None
            }
            ReportScope::File(id) => {
                assert_eq!(missing, Missing::Any);
                Some(u32::from(id))
            }
        };
        self.0.push(format!("{file:?} {}", <&str>::from(report)));
    }
}

#[test]
fn typed_batches_preserve_partial_scope_and_row_order() {
    let kit = instrumentation::recording::Recorder::default();
    let projector = FormService::new(
        RowEncoder::new(kit.clone()),
        crate::row_writer::service::RowWriterService::new(kit.clone()),
        kit.clone(),
    );
    let mut sink = Sink::default();
    projector.project_rows(&mut Batch, &mut sink);
    assert_eq!(
        sink.0,
        ["None missing", "[4, 19]", "Some(4) short", "[8, 9]"]
    );

    let snapshot = kit.snapshot().expect("batch completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["relations.row_writer.partial"].calls, 2);
    assert_eq!(points.len(), 3);
    assert_eq!(points["relations.cells.encode-row"].calls, 2);
    assert_eq!(points["relations.form.project"].calls, 1);
}

struct ObservedDelivery<'a>(&'a std::cell::RefCell<Vec<ReportScope>>);

impl crate::row_writer::interface::ReportDelivery for ObservedDelivery<'_> {
    fn deliver<R>(
        &self,
        out: &mut impl Rows<R>,
        scope: ReportScope,
        report: ReportText<'_>,
        missing: Missing,
    ) {
        self.0.borrow_mut().push(scope);
        match scope {
            ReportScope::Project => out.partial(report, missing),
            ReportScope::File(file) => out.partial_at(file, report, missing),
        }
    }
}

#[test]
fn projection_uses_the_selected_delivery_for_both_report_scopes() {
    let scopes = std::cell::RefCell::default();
    let kit = instrumentation::Off;
    let projector = FormService::new(RowEncoder::new(kit), ObservedDelivery(&scopes), kit);
    let mut sink = Sink::default();
    projector.project_rows(&mut Batch, &mut sink);
    assert_eq!(
        scopes.into_inner(),
        [ReportScope::Project, ReportScope::File(FileId::from(4))]
    );
    assert_eq!(
        sink.0,
        ["None missing", "[4, 19]", "Some(4) short", "[8, 9]"]
    );
}
