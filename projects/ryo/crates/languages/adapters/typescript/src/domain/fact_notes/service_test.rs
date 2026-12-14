//! Import-note cases, the complete note contract and a worker-level reader swap.

use super::interface::FactNotesServicePort;
use super::types::{ImportNote, ImportSpelling, Note, Specifier};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{
    DecodedEntry, TokenOrdinal, TokenSpellings, TokenTextPool, TypeScriptFile,
};
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Kind, Leaf, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::{NameMark, WordSink};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::projects::notes_of;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort as _;
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    ByteSlice, Bytes, Count, Dictionary, FieldCode, FieldRequest, FileId, Flag, Instruments,
    KindBits, NameText, Offset, ParameterKind, Position, PropertyId, SourcePath, Symbol,
    TreeWrite as _, WalkFactoryServicePort as _, WalkRequest, finished,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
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
    let raw = notes_of(path, text);
    let note = postcard(QuietKit).note_in(raw.as_slice()).map_err(drop)?;
    Ok(leaked(shown(&note)))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    check(&super::factory::new(
        crate::factory::tree_readers(QuietKit).1,
        QuietKit,
    ));
    check_reader_selection();
}

/// A numbered import declaration containing one string with a decoded spelling.
fn check(service: &impl FactNotesServicePort) {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let mut builder = ryo_language::writer(&mut tree, count);
    let field = FieldCode::from(0_u16);
    builder.enter_node(
        kind_bits(Kind::Node(Node::ImportDeclaration)),
        field,
        Offset::from(0_u32),
    );
    builder.enter_node(
        kind_bits(Kind::Node(Node::Literal)),
        field,
        Offset::from(7_u32),
    );
    builder.token(
        kind_bits(Kind::Token(Token::String)),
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
        table: finished(&mut builder),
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
    fn numeric_literal_rows(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut Dictionary<impl Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::NumericLiteralRow>,
    ) {
        self.reader.numeric_literal_rows(file, words, rows);
    }
    fn word_sink<'w, K>(
        &self,
        words: &'w mut Dictionary<K>,
        built: &'w mut WordBuffer,
    ) -> WordSink<'w, K>
    where
        K: Instruments,
    {
        self.reader.word_sink(words, built)
    }

    fn kind_bits(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> KindBits {
        self.reader.kind_bits(file, at)
    }

    fn kind(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Kind {
        self.reader.kind(file, at)
    }

    fn is_token(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Leaf {
        self.reader.is_token(file, at)
    }

    fn parent(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Position {
        self.reader.parent(file, at)
    }

    fn children<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_, impl Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.reader.children(file, at)
    }

    fn nodes<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.reader.nodes(tree, at)
    }

    fn specifier(&self, tree: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Flag {
        self.reader.specifier(tree, at)
    }

    fn start_of(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Offset {
        self.reader.start_of(file, at)
    }

    fn end_of(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Offset {
        self.reader.end_of(file, at)
    }

    fn decoded_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_, impl Instruments>,
        at: Position,
    ) -> Option<NameText<'a>> {
        let _previous = self.decodes.fetch_add(1, Ordering::Relaxed);
        self.reader.decoded_of(file, at)
    }

    fn property_of<'a>(
        &self,
        file: &'a TypeScriptFile<'_, impl Instruments>,
        at: Position,
        property: PropertyId,
    ) -> Option<NameText<'a>> {
        self.reader.property_of(file, at, property)
    }

    fn last(&self, file: &TypeScriptFile<'_, impl Instruments>, at: Position) -> Position {
        self.reader.last(file, at)
    }

    fn positions<'a>(
        &'a self,
        file: &'a TypeScriptFile<'_, impl Instruments>,
    ) -> impl Iterator<Item = Position> + 'a {
        self.reader.positions(file)
    }

    fn written<'a>(
        &self,
        file: &TypeScriptFile<'a, impl Instruments>,
        at: Position,
    ) -> NameText<'a> {
        self.reader.written(file, at)
    }

    fn spelling(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut WordSink<'_, impl Instruments>,
        at: Position,
    ) -> Symbol {
        self.reader.spelling(file, words, at)
    }

    fn kind_symbol(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut WordSink<'_, impl Instruments>,
        at: Position,
    ) -> Symbol {
        self.reader.kind_symbol(file, words, at)
    }

    fn parameter_kind(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        at: Position,
    ) -> ParameterKind {
        self.reader.parameter_kind(file, at)
    }

    fn derived(&self, words: &mut WordSink<'_, impl Instruments>, text: NameText<'_>) -> Symbol {
        self.reader.derived(words, text)
    }

    fn text_of<'a>(
        &self,
        words: &'a WordSink<'_, impl Instruments>,
        symbol: Symbol,
    ) -> Option<NameText<'a>> {
        self.reader.text_of(words, symbol)
    }

    fn begin_name(&self, words: &mut WordSink<'_, impl Instruments>) -> NameMark {
        self.reader.begin_name(words)
    }

    fn push_text(&self, words: &mut WordSink<'_, impl Instruments>, text: NameText<'_>) {
        self.reader.push_text(words, text);
    }

    fn push_span(
        &self,
        words: &mut WordSink<'_, impl Instruments>,
        source: ByteSlice<'_>,
        start: Offset,
        end: Offset,
    ) {
        self.reader.push_span(words, source, start, end);
    }

    fn push_name(&self, words: &mut WordSink<'_, impl Instruments>, symbol: Symbol) {
        self.reader.push_name(words, symbol);
    }

    fn end_name(&self, words: &mut WordSink<'_, impl Instruments>, from: NameMark) -> Symbol {
        self.reader.end_name(words, from)
    }
}

/// Request the same encoded note as the linked walk.
struct Capture(Bytes);

impl<W: ryo_language::Fillers<Instruments = QuietKit>> ryo_language::ParsedVisitServicePort<W>
    for Capture
{
    fn visit<'file>(&mut self, file: ryo_language::ParsedFile<'file, QuietKit, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let ryo_language::FileNotes::FromFile(write) = W::notes() else {
            panic!("the TypeScript provider must offer per-file notes")
        };
        write(file.model, &mut self.0);
    }
}

/// Read a real import and a non-import string through the provider's production worker.
fn read_note<W>(worker: &W) -> Vec<String>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut capture = Capture(Bytes::default());
    let result = ryo_language::walk::factory::new(
        worker,
        &mut ryo_language::writer(&mut tree, W::KIND_COUNT),
        &mut W::Scratch::default(),
        &mut capture,
    )
    .walk(WalkRequest {
        path: SourcePath::from("item.ts"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(&b"import './a'; const other = 'ignored';"[..]),
        fields: FieldRequest::Wanted,
    });
    if let Err(error) = result {
        panic!("walk failed {error:?}");
    }
    let Ok(note) = postcard(QuietKit).note_in(capture.0.as_slice()) else {
        panic!("the encoded import note must round-trip")
    };
    shown(&note)
}

fn check_reader_selection() {
    let decodes = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&decodes);
    let traced = crate::factory::build_walk(
        QuietKit,
        crate::domain::language::factory::new,
        move |kit| {
            let (views, reader) = crate::factory::tree_readers(kit);
            (
                views,
                TracedSyntax {
                    reader,
                    decodes: Arc::clone(&observed),
                },
            )
        },
    );
    assert_eq!(
        read_note(&crate::fixtures::contracts::walk()),
        ["./a 0..13"]
    );
    assert_eq!(read_note(&traced.worker()), ["./a 0..13"]);
    assert_eq!(decodes.load(Ordering::Relaxed), 1);
}
