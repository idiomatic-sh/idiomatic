//! Check the fixture edge with actual kernel ports and a known one-column relation.
use crate::provider::{catalog, collect, dictionaries, trees};
use instrumentation::Off;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::schema::AnalyzedSourceRow;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort;

#[test]
fn fixture_collector_distinguishes_values_and_partial_reports() {
    let _words = dictionaries(Off);
    let _trees = trees(Off);
    let relation = Relation::AnalyzedSource;
    assert!(catalog(Off).all().contains(&relation));
    let mut observed = collect(Off);
    observed.write(AnalyzedSourceRow {
        path: FileId::from(17_u32),
    });
    RowsServicePort::<AnalyzedSourceRow>::partial(
        &mut observed,
        ReportText::from("missing path"),
        Missing::Any,
    );
    RowsServicePort::<AnalyzedSourceRow>::partial_at(
        &mut observed,
        FileId::from(17_u32),
        ReportText::from("missing path"),
        Missing::Any,
    );
    RowsServicePort::<AnalyzedSourceRow>::partial(
        &mut observed,
        ReportText::from("file=17 missing path"),
        Missing::Any,
    );
    assert_eq!(observed.rows().get(&relation), Some(&vec![vec![17_u64]]));
    assert_eq!(
        observed.partials().get(&relation),
        Some(&vec![
            String::from("missing path"),
            String::from("file=17 missing path"),
            String::from("cause=file=17 missing path")
        ])
    );
}
