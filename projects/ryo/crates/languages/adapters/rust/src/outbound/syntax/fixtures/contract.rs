//! What every `syntax` adapter must pass: the elements it makes of a source, compared in full with elements written by hand.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::OPAQUE_MACROS;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, OpaqueMacros, ParserScratch};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::interface::SyntaxOutboundPort as RustSyntaxOutboundPort;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::EmbeddedSpans;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::PropertyText;
use ryo_language::TokenDemand;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;

/// One ordinary Rust source request for the parser.
fn request(source: &[u8]) -> WalkRequest<'_> {
    WalkRequest {
        path: SourcePath::from("sample.rs"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
    }
}

/// Bind the same writer and parser storage as a worker visit.
pub(crate) fn parsed<I, S>(
    adapter: &S,
    kit: I,
    source: &[u8],
) -> (impl TreeRead + use<I, S>, ParserScratch)
where
    I: Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
{
    projected(adapter, kit, source, TokenDemand::WithTokens)
}

/// Bind a parser visit with explicit element demand.
pub(crate) fn projected<I, S>(
    adapter: &S,
    kit: I,
    source: &[u8],
    demand: TokenDemand,
) -> (impl TreeRead + use<I, S>, ParserScratch)
where
    I: Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(kit));
    let mut scratch = ParserScratch::default();
    {
        let writer = tree.projected_writer(
            Count::from(syntax_types::kinds().count()),
            demand,
            Count::from(source.len()),
        );
        let request = request(source);
        let result = S::Reader::from((adapter, writer, &mut scratch)).read(&request);
        assert_eq!(result, Ok(()));
        let built = TreeRead::finished(writer).as_ref();
        assert_eq!(FileSummary::from(built).elements, scratch.written);
    }
    (tree, scratch)
}

/// Visit all elements in storage order including expansion segments.
pub(crate) fn positions(tree: &FileColumns) -> impl Iterator<Item = Position> {
    (0..u32::try_from(usize::from(FileSummary::from(tree).elements)).expect("small fixture"))
        .map(Position::from)
}

/// An element of the table: its kind, and the text it spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Want {
    /// Its kind.
    pub(crate) kind: Kind,
    /// The text it spans.
    pub(crate) text: &'static str,
}

/// An element of the table: where it comes from, its kind, and the text it spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Made {
    /// Where it comes from.
    pub(crate) origin: ElementSource,
    /// Its kind and the text it spans.
    pub(crate) element: Want,
    /// The text the adapter's library decoded it to stand for, when it did: the value of a string.
    pub(crate) value: Decoding,
}

/// Where an element of the table comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElementSource {
    /// The file wrote it.
    File,
    /// The adapter read the arguments of the macro call of this kind again.
    Expansion(Kind),
}

/// What the adapter's library decoded an element to stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decoding {
    /// The element stands for the text it spells.
    Plain,
    /// The library decoded it to this text: the value of a string.
    Decoded(&'static str),
}

/// Which macros the adapter is told are opaque: their arguments are never read again.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Told {
    /// The language's built-in macros whose arguments are never code.
    Language,
    /// The macro the row calls, `println!`.
    Called,
}

/// The macro the rows told `Called` call.
const CALLED: [&str; 1] = ["println"];

/// What a row of the contract is given: Rust source text, and which macros are opaque.
type Input = (&'static str, Told);
/// Every element of the table, in order, with where it comes from.
type Value = &'static [Made];
/// A syntax port refuses nothing: the parser recovers from what it cannot read.
type Failure = ();

/// An element written in the file itself, with no decoded value.
const fn own(kind: Kind, text: &'static str) -> Made {
    Made {
        origin: ElementSource::File,
        element: Want { kind, text },
        value: Decoding::Plain,
    }
}

/// A string token whose value the library decoded.
const fn string(text: &'static str, value: &'static str, origin: ElementSource) -> Made {
    Made {
        origin,
        element: Want {
            kind: Kind::Token(Token::String),
            text,
        },
        value: Decoding::Decoded(value),
    }
}

/// The contract's rows: a name, one case word, an input and the elements expected.
pub(crate) const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_function_gives_its_elements_in_order"),
        word: Word::Succeeds,
        input: || ("fn main() {}", Told::Language),
        expect: Expect::Value(&[
            own(Kind::Node(Node::SourceFile), "fn main() {}"),
            own(Kind::Node(Node::Fn), "fn main() {}"),
            own(Kind::Token(Token::FnKw), "fn"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::Name), "main"),
            own(Kind::Token(Token::Ident), "main"),
            own(Kind::Node(Node::ParamList), "()"),
            own(Kind::Token(Token::LParen), "("),
            own(Kind::Token(Token::RParen), ")"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::BlockExpr), "{}"),
            own(Kind::Node(Node::StmtList), "{}"),
            own(Kind::Token(Token::LCurly), "{"),
            own(Kind::Token(Token::RCurly), "}"),
        ]),
    },
    Case {
        name: CaseName("a_string_literal_carries_its_decoded_value"),
        word: Word::Succeeds,
        input: || ("const S: &str = \"a\\nb\";", Told::Language),
        expect: Expect::Value(&[
            own(Kind::Node(Node::SourceFile), "const S: &str = \"a\\nb\";"),
            own(Kind::Node(Node::Const), "const S: &str = \"a\\nb\";"),
            own(Kind::Token(Token::ConstKw), "const"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::Name), "S"),
            own(Kind::Token(Token::Ident), "S"),
            own(Kind::Token(Token::Colon), ":"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::RefType), "&str"),
            own(Kind::Token(Token::Amp), "&"),
            own(Kind::Node(Node::PathType), "str"),
            own(Kind::Node(Node::Path), "str"),
            own(Kind::Node(Node::PathSegment), "str"),
            own(Kind::Node(Node::NameRef), "str"),
            own(Kind::Token(Token::Ident), "str"),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Token(Token::Eq), "="),
            own(Kind::Token(Token::Whitespace), " "),
            own(Kind::Node(Node::Literal), "\"a\\nb\""),
            string("\"a\\nb\"", "a\nb", ElementSource::File),
            own(Kind::Token(Token::Semicolon), ";"),
        ]),
    },
    Case {
        name: CaseName("an_opaque_macro_does_not_reparse_its_arguments"),
        word: Word::Succeeds,
        input: || ("println!(\"hi\");", Told::Called),
        expect: Expect::Value(&[
            own(Kind::Node(Node::SourceFile), "println!(\"hi\");"),
            own(Kind::Node(Node::MacroCall), "println!(\"hi\");"),
            own(Kind::Node(Node::Path), "println"),
            own(Kind::Node(Node::PathSegment), "println"),
            own(Kind::Node(Node::NameRef), "println"),
            own(Kind::Token(Token::Ident), "println"),
            own(Kind::Token(Token::Bang), "!"),
            own(Kind::Node(Node::TokenTree), "(\"hi\")"),
            own(Kind::Token(Token::LParen), "("),
            string("\"hi\"", "hi", ElementSource::File),
            own(Kind::Token(Token::RParen), ")"),
            own(Kind::Token(Token::Semicolon), ";"),
        ]),
    },
];

/// Every element `adapter` writes for `source`, in order, with its origin and decoded value.
#[must_use = "collects every element produced by a syntax adapter for test comparison"]
pub(crate) fn made_by(
    adapter: &impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch>,
    source: &str,
) -> Vec<Made> {
    let (tree, scratch) = parsed(adapter, QuietKit, source.as_bytes());
    observed(&tree, &scratch, source)
}

/// Decode each written element and check the bitset used by field classification.
fn observed(worker: &impl TreeRead, scratch: &ParserScratch, source: &str) -> Vec<Made> {
    let tree = worker.as_ref();
    positions(tree)
        .map(|at| {
            let span = Element::from((tree, at)).span;
            let start = usize::try_from(u32::from(span.start)).expect("small sample");
            let finish = usize::try_from(u32::from(span.end)).expect("small sample");
            let slice = source.get(start..finish).expect("valid sample span");
            let origin = EmbeddedSpans::from(tree)
                .find(|seg| (seg.root..seg.end).contains(&at))
                .map_or(ElementSource::File, |seg| {
                    ElementSource::Expansion(syntax_types::kind_of(
                        Element::from((tree, seg.host)).kind,
                    ))
                });
            let kind = syntax_types::kind_of(Element::from((tree, at)).kind);
            let index = usize::try_from(u32::from(at)).expect("small sample");
            let mask = scratch.token_bits.get(index / 64).expect("token bitset").0;
            assert_eq!(
                mask & (1_u64 << (index % 64)) != 0,
                matches!(kind, Kind::Token(_))
            );
            let value = match worker.property_of(at, PropertyId::from(0_u16)) {
                PropertyText::Recorded(decoded) => {
                    Decoding::Decoded(Box::leak(<&str>::from(decoded).to_owned().into_boxed_str()))
                }
                PropertyText::Unrecorded => Decoding::Plain,
            };
            Made {
                origin,
                element: Want {
                    kind,
                    text: Box::leak(slice.to_owned().into_boxed_str()),
                },
                value,
            }
        })
        .collect()
}

/// A binding writes exactly one file. Fresh bindings reuse the same worker and buffers.
fn check_reuse<S>(adapter: &S)
where
    S: SyntaxOutboundPort<QuietKit, Scratch = ParserScratch>,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = ParserScratch::default();
    for case in CASES.iter().rev() {
        let (text, _) = (case.input)();
        let Expect::Value(expected) = case.expect else {
            panic!("expected a successful syntax case")
        };
        let writer = TreeRead::writer(&mut tree, Count::from(syntax_types::kinds().count()));
        {
            let mut bound = S::Reader::from((adapter, writer, &mut scratch));
            assert_eq!(bound.read(&request(text.as_bytes())), Ok(()));
            assert_eq!(
                bound.read(&request(b"fn main() {}")),
                Err(WalkError::Library)
            );
        }
        let built = TreeRead::finished(writer);
        assert_eq!(usize::from(scratch.written), expected.len());
        assert_eq!(observed(built, &scratch, text), expected);
    }
}

/// Runs the syntax port contract against an adapter constructed by `make`.
pub(crate) fn check<A>(make: impl Fn(OpaqueMacros<'static>) -> A)
where
    A: SyntaxOutboundPort<QuietKit, Scratch = ParserScratch> + RustSyntaxOutboundPort,
{
    cases::run(CASES, Word::Succeeds, |(source, told)| {
        let opaque = match told {
            Told::Language => OpaqueMacros(&OPAQUE_MACROS),
            Told::Called => OpaqueMacros(&CALLED),
        };
        let adapter = make(opaque);
        ryo_replay::report::contract_subject(module_path!(), &adapter);
        let built = made_by(&adapter, source);
        Ok(&*Box::leak(built.into_boxed_slice()))
    });
    let classifier = make(OpaqueMacros(&OPAQUE_MACROS));
    let mut forms = [WordForm::NotIdentifier, WordForm::Identifier];
    classifier.classify_source_words(
        &[NameText::from("holder"), NameText::from("fn")],
        &mut forms,
    );
    assert_eq!(forms, [WordForm::Identifier, WordForm::NotIdentifier]);
    check_reuse(&make(OpaqueMacros(&CALLED)));
}

#[cfg(test)]
mod tests {
    //! The `syntax` port's contract holds an adapter to account: one that makes no elements fails it.
    use crate::domain::syntax::types::ParserScratch;
    use crate::outbound::syntax::interface::SyntaxOutboundPort as RustSyntaxOutboundPort;
    use ryo_language::Instruments;
    use ryo_language::NameText;
    use ryo_language::TreeReadServicePort as TreeRead;
    use ryo_language::connection::concepts::vocabulary::types::WordForm;
    use ryo_language::connection::errors::WalkError;
    use ryo_language::connection::types::WalkRequest;
    use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as SyntaxReadServicePort;
    use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;

    /// An adapter that makes nothing of any source.
    struct Nothing;

    impl RustSyntaxOutboundPort for Nothing {
        fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
            for (_, slot) in texts.iter().zip(out) {
                *slot = WordForm::NotIdentifier;
            }
        }
    }

    impl<I: Instruments> SyntaxOutboundPort<I> for Nothing {
        type Scratch = ParserScratch;
        fn scratch(&self) -> Self::Scratch {
            ParserScratch::default()
        }
        type Reader<'a, Tree: TreeRead> = Nothing;
    }

    impl<Tree: TreeRead> From<(&Nothing, &mut Tree, &mut ParserScratch)> for Nothing {
        fn from(_: (&Nothing, &mut Tree, &mut ParserScratch)) -> Self {
            Self
        }
    }

    impl SyntaxReadServicePort for Nothing {
        fn read(&mut self, _request: &WalkRequest<'_>) -> Result<(), WalkError> {
            Ok(())
        }
    }

    #[test]
    #[should_panic(expected = "a_function_gives_its_elements_in_order")]
    fn an_adapter_that_makes_nothing_breaks_the_contract() {
        super::check(|_| Nothing);
    }
}
