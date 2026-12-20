//! Import-note cases, the complete note contract and a worker-level reader swap.
use super::interface::FactNotesServicePort;
use super::types::{ImportNote, ImportSpelling, Note, Specifier};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{
    DecodedEntry, TokenOrdinal, TokenSpellings, TokenTextPool, TypeScriptFile,
};
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, Leaf, PatternNode};
use crate::domain::syntax_reading::interface::NumericLiteralRowsServicePort;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::manifest as projects;
use crate::outbound::notes::adapters::postcard;
use crate::outbound::notes::interface::NotesOutboundPort as _;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;

use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::KindBits;
use ryo_language::NameText;
use ryo_language::NumericLiteralRow;
use ryo_language::Offset;
use ryo_language::ParameterKind;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::fillers::interface::FileNotes;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::WalkRequest;

use crate::domain::syntax_reading::types::ElementProperty;
use crate::domain::syntax_reading::types::InternedText;
use crate::domain::syntax_reading::types::TypeScriptDecodedText;
use ryo_language::project::types::FlowRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use strum::EnumCount as _;

/// What a case starts from: a file, its path and its text: its notes, read back, each import shown as `specifier start..end`.
#[derive(Clone, Copy, Debug)]
struct Given(&'static str, &'static str);

type Input = Given;
type Value = &'static [&'static str];
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("each_module_imported_by_a_string_is_noted_with_its_place"),
        word: Word::Succeeds,
        input: || {
            Given(
                "item.ts",
                "import a from './a';\nexport * from \"../b\";\nexport { c } from './c.js';\nimport d = require('d');\nconst e = import('./e');\nexport const f = 1;\nimport type { G } from './g';\n",
            )
        },
        expect: Expect::Value(&[
            "./a 0..20",
            "../b 21..42",
            "./c.js 43..70",
            "d 71..95",
            "./e 106..119",
            "./g 141..170",
        ]),
    },
    Case {
        name: CaseName("a_script_block_s_imports_are_noted_at_their_place_in_the_file"),
        word: Word::Succeeds,
        input: || {
            Given(
                "item.vue",
                "<template><p>hi</p></template>\n<script lang=\"ts\">\nimport a from './a';\n</script>\n",
            )
        },
        expect: Expect::Value(&["./a 50..70"]),
    },
    Case {
        name: CaseName("a_file_with_no_import_is_noted_with_none"),
        word: Word::Succeeds,
        input: || Given("item.ts", "const x = 1;\n"),
        expect: Expect::Value(&[]),
    },
];

/// Each import of `note`, as `specifier start..end`.
fn shown(note: &Note) -> Vec<String> {
    note.imports
        .iter()
        .map(|import| {
            format!(
                "{} {}..{}",
                import.specifier.0,
                u32::from(import.start),
                u32::from(import.end)
            )
        })
        .collect()
}

/// `lines`, leaked: a case compares them with text that lives for the whole run.
fn leaked(lines: Vec<String>) -> Value {
    let lines: Vec<&'static str> = lines
        .into_iter()
        .map(|line| &*Box::leak(line.into_boxed_str()))
        .collect();
    Box::leak(lines.into_boxed_slice())
}

fn subject(Given(path, text): Input) -> Result<Value, Failure> {
    let raw = projects::notes_of(path, text);
    let note = postcard::factory::new(QuietKit)
        .note_in(ByteSlice::from(&raw))
        .map_err(drop)?;
    Ok(leaked(shown(&note)))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
    check(&super::factory::new(
        crate::fixtures::contracts::tree_readers(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        )
        .1,
        QuietKit,
    ));
    check_reader_selection();
}

/// A numbered import declaration containing one string with a decoded spelling.
fn check(service: &impl FactNotesServicePort) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let builder = TreeRead::writer(&mut tree, count);
    let field = FieldCode::from(0_u16);
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::ImportDeclaration)),
        field,
        Offset::from(0_u32),
    );
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Literal)),
        field,
        Offset::from(7_u32),
    );
    builder.token(
        syntax_types::kind_bits(Kind::Token(Token::String)),
        field,
        Offset::from(7_u32),
        Offset::from(12_u32),
    );
    builder.leave_node(Offset::from(12_u32));
    builder.leave_node(Offset::from(13_u32));
    let decoded = TokenSpellings {
        texts: TokenTextPool("./a".into()),
        places: vec![DecodedEntry {
            token: TokenOrdinal(0),
            start: Offset::from(0_u32),
            end: Offset::from(3_u32),
        }],
    };
    let file = TypeScriptFile {
        table: TreeRead::finished(builder).as_ref(),
        source: ByteSlice::from(&b"import './a';"[..]),
        file: FileId::from(0_u32),
        model: &mut ReadIndexes::default(),
        semantics: None,
        flow: None,
        patterns: None,
        decoded: &decoded,
    };
    let expected = Note {
        imports: vec![ImportNote {
            specifier: Specifier("./a".into()),
            start: Offset::from(0_u32),
            end: Offset::from(13_u32),
            text: ImportSpelling("import'./a';".into()),
        }],
    };
    assert_eq!(service.noted(&file), expected);
}

/// Records the decoded module strings requested by the worker's note extractor.
#[derive(Clone)]
struct TracedSyntax<S> {
    /// Use real parser data for every operation.
    reader: S,
    /// Shared only with the test caller.
    decodes: Arc<AtomicUsize>,
}

impl<S: SyntaxReadingServicePort> SyntaxReadingServicePort for TracedSyntax<S> {
    type Instruments = S::Instruments;
    type NumericLiteralRows<'a, Out: RowsServicePort<NumericLiteralRow> + 'a>
        = TracedRows<S::NumericLiteralRows<'a, Out>>
    where
        Self: 'a;
    fn word_sink<'w>(&self, words: &'w mut Dictionary, built: &'w mut WordBuffer) -> WordSink<'w> {
        self.reader.word_sink(words, built)
    }

    fn kind_bits(&self, file: &TypeScriptFile<'_>, at: Position) -> KindBits {
        self.reader.kind_bits(file, at)
    }

    fn kind(&self, file: &TypeScriptFile<'_>, at: Position) -> Kind {
        self.reader.kind(file, at)
    }

    fn is_token(&self, file: &TypeScriptFile<'_>, at: Position) -> Leaf {
        self.reader.is_token(file, at)
    }

    fn parent(&self, file: &TypeScriptFile<'_>, at: Position) -> Position {
        self.reader.parent(file, at)
    }

    fn children<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.reader.children(file, at)
    }

    fn nodes<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.reader.nodes(tree, at)
    }

    fn specifier(&self, tree: &TypeScriptFile<'_>, at: Position) -> Flag {
        self.reader.specifier(tree, at)
    }

    fn start_of(&self, file: &TypeScriptFile<'_>, at: Position) -> Offset {
        self.reader.start_of(file, at)
    }

    fn end_of(&self, file: &TypeScriptFile<'_>, at: Position) -> Offset {
        self.reader.end_of(file, at)
    }

    fn decoded_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> TypeScriptDecodedText<'a> {
        let _previous = self.decodes.fetch_add(1, Ordering::Relaxed);
        self.reader.decoded_of(file, at)
    }

    fn property_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_>,
        at: Position,
        property: PropertyId,
    ) -> ElementProperty<'a> {
        self.reader.property_of(file, at, property)
    }

    fn last(&self, file: &TypeScriptFile<'_>, at: Position) -> Position {
        self.reader.last(file, at)
    }

    fn positions<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_>,
    ) -> impl Iterator<Item = Position> + 'a {
        self.reader.positions(file)
    }

    fn written<'a>(&self, file: &TypeScriptFile<'a>, at: Position) -> NameText<'a> {
        self.reader.written(file, at)
    }

    fn spelling(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        self.reader.spelling(file, words, at)
    }

    fn kind_symbol(
        &self,
        file: &TypeScriptFile<'_>,
        words: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        self.reader.kind_symbol(file, words, at)
    }

    fn parameter_kind(&self, file: &TypeScriptFile<'_>, at: Position) -> ParameterKind {
        self.reader.parameter_kind(file, at)
    }

    fn derived(&self, words: &mut WordSink<'_>, text: NameText<'_>) -> Symbol {
        self.reader.derived(words, text)
    }

    fn text_of<'a>(&self, words: &'a WordSink<'_>, symbol: Symbol) -> InternedText<'a> {
        self.reader.text_of(words, symbol)
    }
}

/// Request the same encoded note as the linked walk.
struct Capture<'a, W>(Bytes, &'a W);

impl<W: FillersServicePort<Instruments = QuietKit>> ParsedVisitServicePort<W> for Capture<'_, W> {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let FileNotes::FromFile(write) = self.1.notes() else {
            panic!("the TypeScript provider must offer per-file notes")
        };
        write(self.1, file.model, &mut self.0);
    }
}

/// Read a real import and a non-import string through the provider's production worker.
fn read_note<W>(worker: &W) -> Vec<String>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut capture = Capture(Bytes::default(), worker);
    let result = W::UseCase::from((
        worker,
        TreeRead::writer(&mut tree, W::KIND_COUNT),
        &mut worker.parser_scratch(),
        &mut capture,
    ))
    .walk(WalkRequest {
        path: SourcePath::from("item.ts"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(&b"import './a'; const other = 'ignored';"[..]),
        fields: FieldRequest::Wanted,
    });
    if let Err(error) = result {
        panic!("walk failed {error:?}");
    }
    let Ok(note) = postcard::factory::new(QuietKit).note_in(ByteSlice::from(&capture.0)) else {
        panic!("the encoded import note must round-trip")
    };
    shown(&note)
}

fn check_reader_selection() {
    let decodes = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&decodes);
    let words = ryo_provider_fixtures::dictionaries(QuietKit);
    let trees = ryo_provider_fixtures::trees(QuietKit);
    let lookup = FileTrees::lookup(&trees);
    let traced = crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_provider_fixtures::cells(QuietKit),
                source: crate::lib_test::wiring::source(QuietKit),
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    QuietKit,
                    words.clone(),
                    ryo_provider_fixtures::cells(QuietKit),
                ),
                relations: FlowRoles {
                    flow_words: ryo_language::author::concepts::flow::factory::new(QuietKit),
                    terms: ryo_provider_fixtures::terms(QuietKit),
                    keys: ryo_language::author::concepts::keys::factory::new(QuietKit),
                    flow_source: crate::lib_test::wiring::source(QuietKit),
                    decoded: ryo_language::author::concepts::decoded::factory::new(QuietKit),
                },
            },
            constructors: (
                crate::outbound::syntax::adapters::oxc_parser::factory::new,
                crate::domain::language::factory::new,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                (
                    crate::outbound::embedded::adapters::vue::factory::new,
                    crate::outbound::embedded::adapters::svelte::factory::new,
                ),
                postcard::factory::new,
                crate::domain::file_view::factory::new,
                move |kit, decoder, dictionaries, selected_lookup, views| TracedSyntax {
                    reader: crate::domain::syntax_reading::factory::new(
                        kit,
                        decoder,
                        dictionaries,
                        selected_lookup,
                        views,
                    ),
                    decodes: observed,
                },
                crate::domain::fields::factory::new,
                crate::domain::model::factory::new,
                crate::domain::field_placing::factory::new,
                crate::domain::field_holding::factory::new,
                crate::domain::numbered_fields::factory::new,
                crate::domain::fact_notes::factory::new,
                crate::domain::buffers::factory::new,
                crate::factory::build_readers,
            ),
        },
    );
    assert_eq!(
        read_note(&crate::fixtures::contracts::walk()),
        ["./a 0..13"]
    );
    assert_eq!(read_note(&traced), ["./a 0..13"]);
    assert_eq!(decodes.load(Ordering::Relaxed), 1);
}

/// Preserve the selected numeric projection while tracing module decoding.
struct TracedRows<R>(R);
impl<'a, S: SyntaxReadingServicePort, Out: RowsServicePort<NumericLiteralRow> + 'a>
    From<(&'a TracedSyntax<S>, &'a mut Out)> for TracedRows<S::NumericLiteralRows<'a, Out>>
{
    fn from((traced, out): (&'a TracedSyntax<S>, &'a mut Out)) -> Self {
        Self(S::NumericLiteralRows::from((&traced.reader, out)))
    }
}
impl<R: NumericLiteralRowsServicePort> NumericLiteralRowsServicePort for TracedRows<R> {
    fn numeric_literal_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        self.0.numeric_literal_rows(file, words);
    }
}
