//! External reader for original Ruff documents.
use instrumentation::Off;
use ryo_ryoql::{DocumentSyntaxEnv, DocumentSyntaxService, QuerySourceId, QueryView, Syntax as _};

struct Environment;
impl DocumentSyntaxEnv for Environment {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}

#[test]
fn reads_the_shipped_log009_root_and_all_twelve_reachable_fragments() {
    let parser = DocumentSyntaxService::<Environment>::new(
        ryo_ryoql::ProgramTextService::new(
            ryo_ryoql::ProgramLineService::new(
                ryo_ryoql::QuerySyntaxService::new(ryo_ryoql::QueryTokensService::new(Off), Off),
                ryo_ryoql::QueryTokensService::new(Off),
                Off,
            ),
            ryo_ryoql::ProgramIdentityService::new(Off),
            Off,
        ),
        Off,
    );
    let root = include_str!("fixtures/check/django/rule.ryoql");
    let program = parser
        .read(QueryView::from(root))
        .expect("valid shipped LOG009 root");
    assert_eq!(program.emit.step.0.to_string(), "violations");
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/check/django/fragments");
    let mut parsed = Vec::new();
    for entry in std::fs::read_dir(directory).expect("original fixture directory") {
        let entry = entry.expect("fixture entry");
        let file = entry.path();
        let name = file
            .file_stem()
            .and_then(std::ffi::OsStr::to_str)
            .expect("UTF-8 fragment");
        let source = std::fs::read_to_string(&file).expect("original source");
        let fragment = parser
            .read_fragment(
                &QuerySourceId::from(QueryView::from(name)),
                QueryView::from(source.as_str()),
            )
            .expect("valid shipped fragment");
        assert_ne!(fragment.steps.as_slice(), &[]);
        parsed.push(name.to_owned());
    }
    assert_eq!(parsed.len(), 12);
}
