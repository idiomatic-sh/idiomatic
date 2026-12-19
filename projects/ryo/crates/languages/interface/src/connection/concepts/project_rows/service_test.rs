//! Unit tests for `ProjectFileRows`.
use super::factory;
use super::interface::ProjectRowsServicePort;
use super::types::ProjectFileRows;
use crate::connection::concepts::project_rows::types::Delivery;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_relations::catalog::schema::{SourceDependencyRow, WorkspaceMemberRow};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText, RowKind};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Default, PartialEq, Eq)]
struct Recorded {
    events: Vec<String>,
}

macro_rules! recording_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::catalog::schema::$row> for Recorded {
                fn write(&mut self, _row: ::ryo_relations::catalog::schema::$row) {
                    self.events.push(format!("row:{:?}", Relation::$variant));
                }

                fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
                    self.events.push(format!(
                        "partial:{:?}:{}:{:?}",
                        Relation::$variant,
                        <&str>::from(report),
                        missing
                    ));
                }

                fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
                    self.events.push(format!(
                        "partial_at:{:?}:{}:{}:{:?}",
                        Relation::$variant,
                        u32::from(file),
                        <&str>::from(report),
                        missing
                    ));
                }
            }
        )* )*
    };
}

ryo_relations::each_relation!(recording_rows);

#[test]
fn drains_rows_and_partials_in_emission_order() {
    let mut sink = ProjectFileRows::default();
    Rows::<WorkspaceMemberRow>::write(
        &mut sink,
        WorkspaceMemberRow {
            workspace: FileId::from(1_u32),
            package: FileId::from(2_u32),
        },
    );
    Rows::<SourceDependencyRow>::partial(
        &mut sink,
        ReportText::from("unresolved import"),
        Missing::Any,
    );
    Rows::<WorkspaceMemberRow>::partial_at(
        &mut sink,
        FileId::from(7_u32),
        ReportText::from("missing member"),
        Missing::Kind(RowKind::from("member")),
    );
    Rows::<SourceDependencyRow>::partial_at(
        &mut sink,
        FileId::from(9_u32),
        ReportText::from("dynamic path"),
        Missing::Any,
    );

    let mut recorded = Recorded::default();
    let _delivered = Delivery::from((&mut sink, &mut recorded));

    assert_eq!(
        recorded.events,
        vec![
            "row:WorkspaceMember".to_owned(),
            "partial:SourceDependency:unresolved import:Any".to_owned(),
            "partial_at:WorkspaceMember:7:missing member:Kind(RowKind(\"member\"))".to_owned(),
            "partial_at:SourceDependency:9:dynamic path:Any".to_owned(),
        ],
        "drain_into forwards rows and partials in exact emission order"
    );

    let mut second = Recorded::default();
    let _next_delivery = Delivery::from((&mut sink, &mut second));
    assert!(
        second.events.is_empty(),
        "second drain_into after draining emits nothing"
    );
}

#[derive(Default, Clone)]
struct DeliveryProbe(Arc<AtomicUsize>);
impl Instruments for DeliveryProbe {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        assert_eq!(
            point,
            instrumentation::point_literal(b"language.project.delivery")
        );
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(
            start,
            instrumentation::point_literal(b"language.project.delivery")
        );
        let [count] = counts else {
            panic!("expected one batch count")
        };
        assert_eq!(count.name, instrumentation::count_literal(b"entries"));
        assert_eq!(u64::from(count.value), 2);
        let _previous = self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}

#[test]
fn validated_delivery_counts_only_nonempty_batches_and_includes_partial_scope() {
    let probe = DeliveryProbe::default();
    let mut recorded = Recorded::default();
    let mut rows = ProjectFileRows::default();
    Rows::<SourceDependencyRow>::partial_at(
        &mut rows,
        FileId::from(7),
        ReportText::from("gap"),
        Missing::Any,
    );
    rows.write(WorkspaceMemberRow {
        workspace: FileId::from(4),
        package: FileId::from(9),
    });
    let mut destination = ProjectFileRows::default();
    factory::new(probe.clone()).deliver(rows, &mut destination);
    factory::new(probe.clone()).deliver(ProjectFileRows::default(), &mut destination);
    let _delivered = Delivery::from((&mut destination, &mut recorded));
    assert_eq!(probe.0.load(Ordering::SeqCst), 1);
    assert_eq!(
        recorded.events,
        [
            "partial_at:SourceDependency:7:gap:Any",
            "row:WorkspaceMember"
        ]
    );
}

#[test]
fn delivery_moves_the_batch_and_reuses_a_drained_destination() {
    let row = WorkspaceMemberRow {
        workspace: FileId::from(1),
        package: FileId::from(2),
    };
    let mut first = ProjectFileRows::default();
    first.write(row);
    let storage = first.entries.as_ptr();
    let mut destination = ProjectFileRows::default();
    factory::new(Off).deliver(first, &mut destination);
    assert_eq!(destination.entries.as_ptr(), storage);

    let _delivered = Delivery::from((&mut destination, &mut Recorded::default()));
    let mut next = ProjectFileRows::default();
    next.write(row);
    factory::new(Off).deliver(next, &mut destination);
    assert_eq!(destination.entries.as_ptr(), storage);
    assert_eq!(destination.entries.len(), 1);
}

#[test]
fn delivery_counts_each_compact_row_and_keeps_partial_reports_in_order() {
    let mut batch = ProjectFileRows::default();
    let row = |package: u32| WorkspaceMemberRow {
        workspace: FileId::from(1),
        package: FileId::from(package),
    };
    batch.write(row(2));
    batch.write(row(3));
    let probe = DeliveryProbe::default();
    let mut destination = ProjectFileRows::default();
    destination.write(row(1));
    factory::new(probe.clone()).deliver(batch, &mut destination);
    let mut expected = ProjectFileRows::default();
    expected.write(row(1));
    expected.write(row(2));
    expected.write(row(3));
    assert_eq!(destination, expected);
    assert_eq!(probe.0.load(Ordering::SeqCst), 1);
    Rows::<SourceDependencyRow>::partial(&mut destination, ReportText::from("gap"), Missing::Any);
    destination.write(row(4));
    let mut recorded = Recorded::default();
    let _delivered = Delivery::from((&mut destination, &mut recorded));
    assert_eq!(
        recorded.events,
        [
            "row:WorkspaceMember",
            "row:WorkspaceMember",
            "row:WorkspaceMember",
            "partial:SourceDependency:gap:Any",
            "row:WorkspaceMember",
        ]
    );
}

#[test]
fn empty_batch_preserves_destination() {
    check(&factory::new(Off));
}

fn check(service: &impl ProjectRowsServicePort) {
    let mut destination = ProjectFileRows::default();
    destination.write(WorkspaceMemberRow {
        workspace: FileId::from(2),
        package: FileId::from(3),
    });
    let before = destination.clone();
    service.deliver(ProjectFileRows::default(), &mut destination);
    assert_eq!(destination, before);
}
