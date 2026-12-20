//! Checks ordinary and custom registration, then verifies vocabulary and token words
//! in a numbered walk over a Rust file.
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::wiring;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::TokenDemand;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
/// A typed alternate registrar that retains the caller's storage and token policy.
struct CaptureRegistrar<T, S> {
    /// File storage.
    trees: T,
    /// Policy for token spellings.
    tokens: S,
}
impl<
    T: FileTrees,
    S: TokenWordsServicePort<Table: Send + Sync + 'static> + Clone + Send + Sync + 'static,
> RegistrarServicePort for CaptureRegistrar<T, S>
{
    type Trees = T;
    fn trees(&self) -> &T {
        &self.trees
    }
    type Table = S;
    fn symbol_table(&self) -> S {
        self.tokens.clone()
    }
}

/// Count the kinds published by the alternate registration edge.
fn registration() -> Result<usize, String> {
    let registrar = CaptureRegistrar {
        tokens: ryo_language::author::concepts::token_words::factory::new(
            wiring::table(QuietKit),
            QuietKit,
        ),
        trees: ryo_provider_fixtures::trees(QuietKit),
    };
    let dependencies = || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(QuietKit),
        context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&registrar.trees).clone();
    let keys = ryo_language::author::concepts::keys::factory::new(QuietKit);
    let selected = ryo_language::factory::new(QuietKit, dependencies, move |observer: QuietKit| {
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer),
            source: (),
            diagnostics: (),
            relations: wiring::roles(observer, keys.clone()),
        }
    });
    let registered = ryo_rust::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(QuietKit),
        ryo_provider_fixtures::catalog(QuietKit),
        ryo_provider_fixtures::description(QuietKit),
        &registrar,
    )
    .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
    let reg_kinds = usize::from(registered.as_ref().walk.kind_count());
    assert_eq!(
        registered.as_ref().identity.name.as_ref(),
        "rust",
        "registered language name must be rust"
    );
    assert!(reg_kinds > 0, "registered kind count must be positive");

    Ok(reg_kinds)
}
/// Runs the numbered visit integration check.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    let reg_kinds = registration()?;
    let language = super::contract::provider(QuietKit)
        .map_err(|err| format!("ryo_rust::factory::new failed: {err}"))?;
    let walk = language.as_ref().walk.as_ref();
    assert_eq!(
        usize::from(walk.kind_count()),
        reg_kinds,
        "linked kind count must match registered kind count"
    );
    assert_eq!(
        walk.node_id_demand(),
        TokenDemand::NodesOnly,
        "outer Rust node IDs precede every token"
    );
    let vocab = walk.vocabulary();
    assert_eq!(
        vocab.kinds.0.len(),
        reg_kinds,
        "vocabulary kind names must match kind_count"
    );
    assert!(
        !vocab.fields.0.is_empty(),
        "field vocabulary must not be empty"
    );
    assert_eq!(
        walk.named_declarations().len(),
        1,
        "rust declares exactly one named relation"
    );

    let mut reader = walk.open();

    let mut symbols = Symbols::default();
    let source = b"fn main() { println!(\"{}\", 1); }\n";
    let visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("src/main.rs"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_slice()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Wanted,
    };
    let mut lent = 0_usize;
    reader
        .visit(visit, &mut symbols, &mut |file, _syms| {
            lent += 1;
            let count = usize::from(FileSummary::from(file.tree).elements);
            assert!(count > 0, "numbered file tree must hold elements");
            assert_eq!(
                file.words.len(),
                count,
                "numbered words slice must align with FileColumns element_count"
            );
        })
        .map_err(|err| format!("numbered visit failed: {err:?}"))?;
    assert_eq!(lent, 1, "the visit lends the file once");
    Ok(())
}
