//! Check the fixture edge with actual kernel ports and a known one-column relation.
use instrumentation::Off;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::schema::AnalyzedSourceRow;
use ryo_relations::catalog::types::{Class, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort;
use ryo_relations::terms::interface::TermsServicePort as _;
use ryo_relations::terms::types::SymbolMeaning;

#[test]
fn fixture_collector_distinguishes_values_and_partial_reports() {
    assert_eq!(
        crate::terms(Off).symbol_meaning(7_u32.into()),
        SymbolMeaning::Name
    );
    assert!(crate::Collect::new(crate::cells(Off)).rows().is_empty());
    let _words = crate::dictionaries(Off);
    let _trees = crate::trees(Off);
    let relation = Relation::AnalyzedSource;
    assert_eq!(crate::description(Off).class_of(relation), Class::Manifest);
    assert!(crate::catalog(Off).all().contains(&relation));
    let mut observed = crate::collect(Off);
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
    assert_eq!(
        observed.raw_partials(),
        &[
            (relation, String::from("missing path"), Missing::Any),
            (relation, String::from("file=17 missing path"), Missing::Any)
        ]
    );
    assert_eq!(
        observed.raw_partials_at(),
        &[(
            relation,
            FileId::from(17_u32),
            String::from("missing path"),
            Missing::Any
        )]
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
