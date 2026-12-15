//! The library's own events of a file, as the parser gives them: what the walk reads the library's tree from. `toml_parser` gives a
//! stream of events, every byte of the file in one of them; each is recorded with what it is to the constructs of TOML and the kind of
//! its token, the scalars as the library's decoder classifies them. Arrays and inline tables nest no deeper than the `toml` crate
//! reads, as the adapter tells the parser.
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Offset;
use std::collections::VecDeque;
use toml_parser::decoder::{Encoding, ScalarKind};
use toml_parser::lexer::TokenKind;
use toml_parser::parser::{Event, EventKind, RecursionGuard};
use toml_parser::{ParseError, Raw, Source, Span, parser};

/// Maximum nesting depth for arrays and inline tables, matching the `toml` crate.
const MAX_NESTING: usize = 80;

/// The token kind of a string, by the encoding the library gives it, named here and not through the adapter's schemas.
fn string_kind(encoding: Encoding) -> Kind {
    Kind::Token(match encoding {
        Encoding::BasicString => Token::BasicString,
        Encoding::LiteralString => Token::LiteralString,
        Encoding::MlBasicString => Token::MlBasicString,
        Encoding::MlLiteralString => Token::MlLiteralString,
    })
}

/// The kind of an unquoted scalar by the class the library's decoder gives it: an unquoted string is no value of TOML, so text the
/// parser could not read.
fn scalar_kind(class: ScalarKind) -> Kind {
    match class {
        ScalarKind::String => Kind::Extra(Extra::Error),
        ScalarKind::Boolean(_) => Kind::Token(Token::Boolean),
        ScalarKind::DateTime => Kind::Token(Token::DateTime),
        ScalarKind::Float => Kind::Token(Token::Float),
        ScalarKind::Integer(_) => Kind::Token(Token::Integer),
    }
}

/// What an event of the parser is to the constructs: the opening or closing of a header, or of an array or an inline table; a part
/// of a key, or the dot between two; the `=` of a key-value; a value; what ends an entry before its value (a comma, a comment or a
/// line end); or white space or text the parser could not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// The `[` or `[[` of a header, opening the table of the kind it carries.
    HeaderOpen(Kind),
    /// The `]` or `]]` that ends a header.
    HeaderClose,
    /// The bracket or brace that opens an array or an inline table of the kind it carries.
    Open(Kind),
    /// The bracket or brace that closes an array or an inline table of the kind it carries.
    Close(Kind),
    /// One part of a key, bare or quoted.
    KeyPart,
    /// The `.` between two parts of a dotted key.
    KeyDot,
    /// The `=` between a key and its value.
    Equals,
    /// A scalar value.
    Value,
    /// What ends an entry before its value: a comma, a comment or a line end.
    Ends,
    /// White space, or text the parser could not read.
    Plain,
}

/// One event of the parser: its role, the kind of its token and its bytes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Recorded {
    /// What the event is to the constructs of TOML.
    pub(super) role: Role,
    /// The kind of the event's token.
    pub(super) kind: Kind,
    /// The offset of the event's first byte.
    pub(super) start: Offset,
    /// The offset just past the event's last byte.
    pub(super) end: Offset,
}

/// The events as they come, with the nesting the parser is told to stop at.
struct Recorder<'s> {
    /// The text parsed, which an unquoted scalar's bytes are read from to classify it.
    source: Source<'s>,
    /// The events recorded so far, in the order the parser gave them.
    events: Vec<Recorded>,
    /// How many arrays and inline tables are open, which the parser is told to stop nesting at.
    depth: usize,
    /// How many openings past the nesting limit were refused, whose closings are refused too.
    refused: usize,
    /// The arrays and inline tables open, the innermost last: what a comma separates.
    nesting: Vec<Kind>,
}

impl Recorder<'_> {
    /// Records the event over `span` with its role and its token's kind.
    fn push(&mut self, role: Role, kind: Kind, span: Span) {
        self.events.push(Recorded {
            role,
            kind,
            start: Offset::from(u32::try_from(span.start()).unwrap_or(u32::MAX)),
            end: Offset::from(u32::try_from(span.end()).unwrap_or(u32::MAX)),
        });
    }

    /// Opens an array or an inline table of `kind` at its `bracket`, unless the nesting limit refuses it.
    fn open(&mut self, kind: Kind, bracket: Kind, span: Span) {
        if self.depth >= MAX_NESTING {
            self.refused += 1;
            self.push(Role::Plain, Kind::Extra(Extra::Error), span);
            return;
        }
        self.depth += 1;
        self.nesting.push(kind);
        self.push(Role::Open(kind), bracket, span);
    }

    /// Closes the innermost array or inline table of `kind` at its `bracket`, or records a refused one's closing as text the
    /// parser could not read.
    fn close(&mut self, kind: Kind, bracket: Kind, span: Span) {
        if self.refused > 0 {
            self.refused -= 1;
            self.push(Role::Plain, Kind::Extra(Extra::Error), span);
            return;
        }
        self.depth = self.depth.saturating_sub(1);
        let _: Option<Kind> = self.nesting.pop();
        self.push(Role::Close(kind), bracket, span);
    }
    /// Consume one parser event immediately, without collecting an intermediate list.
    fn receive(&mut self, event: Event) {
        let span = event.span();
        let encoding = event.encoding();
        match event.kind() {
            EventKind::StdTableOpen => {
                self.push(
                    Role::HeaderOpen(Kind::Node(Node::StdTable)),
                    Kind::Token(Token::StdTableOpen),
                    span,
                );
            }
            EventKind::StdTableClose => {
                self.push(Role::HeaderClose, Kind::Token(Token::StdTableClose), span);
            }
            EventKind::ArrayTableOpen => {
                self.push(
                    Role::HeaderOpen(Kind::Node(Node::ArrayTable)),
                    Kind::Token(Token::ArrayTableOpen),
                    span,
                );
            }
            EventKind::ArrayTableClose => {
                self.push(Role::HeaderClose, Kind::Token(Token::ArrayTableClose), span);
            }
            EventKind::InlineTableOpen => {
                self.open(
                    Kind::Node(Node::InlineTable),
                    Kind::Token(Token::InlineTableOpen),
                    span,
                );
            }
            EventKind::InlineTableClose => {
                self.close(
                    Kind::Node(Node::InlineTable),
                    Kind::Token(Token::InlineTableClose),
                    span,
                );
            }
            EventKind::ArrayOpen => {
                self.open(Kind::Node(Node::Array), Kind::Token(Token::ArrayOpen), span);
            }
            EventKind::ArrayClose => {
                self.close(
                    Kind::Node(Node::Array),
                    Kind::Token(Token::ArrayClose),
                    span,
                );
            }
            EventKind::SimpleKey => {
                let kind = encoding.map_or(Kind::Token(Token::UnquotedKey), string_kind);
                self.push(Role::KeyPart, kind, span);
            }
            EventKind::KeySep => {
                self.push(Role::KeyDot, Kind::Token(Token::DotSep), span);
            }
            EventKind::KeyValSep => {
                self.push(Role::Equals, Kind::Token(Token::KeyvalSep), span);
            }
            EventKind::Scalar => {
                let kind = match encoding {
                    Some(_) | None if span.is_empty() => Kind::Extra(Extra::Error),
                    Some(quoted) => string_kind(quoted),
                    // The library's decoder classifies an unquoted scalar.
                    None => scalar_kind(
                        Raw::new_unchecked(
                            self.source
                                .input()
                                .get(span.start()..span.end())
                                .unwrap_or_default(),
                            None,
                            span,
                        )
                        .decode_scalar(&mut String::new(), &mut |_: ParseError| {}),
                    ),
                };
                self.push(Role::Value, kind, span);
            }
            EventKind::ValueSep => {
                let separator = if self.nesting.last() == Some(&Kind::Node(Node::InlineTable)) {
                    Token::InlineTableSep
                } else {
                    Token::ArraySep
                };
                self.push(Role::Ends, Kind::Token(separator), span);
            }
            EventKind::Whitespace => {
                self.push(Role::Plain, Kind::Token(Token::Ws), span);
            }
            EventKind::Comment => {
                self.push(Role::Ends, Kind::Token(Token::Comment), span);
            }
            EventKind::Newline => {
                self.push(Role::Ends, Kind::Token(Token::Newline), span);
            }
            EventKind::Error => {
                self.push(Role::Plain, Kind::Extra(Extra::Error), span);
            }
        }
    }
}

/// The parser's events of `text`, in the order it gives them.
pub(super) fn events(text: &str) -> Vec<Recorded> {
    let source = Source::new(text);
    let lexed = source.lex().into_vec();
    let mut recorder = Recorder {
        source,
        events: Vec::new(),
        depth: 0,
        refused: 0,
        nesting: Vec::new(),
    };
    // The fixture can keep a second event stream. Parse long flat keys with
    // the library's iterative key parser, independently of the writer.
    let mut parts = 0_usize;
    let mut keys = VecDeque::new();
    let mut receive = |event: Event| {
        if event.kind() == EventKind::SimpleKey {
            parts += 1;
        }
        if matches!(
            event.kind(),
            EventKind::KeyValSep | EventKind::StdTableClose | EventKind::ArrayTableClose
        ) {
            parts = 0;
        }
        if parts > MAX_NESTING && matches!(event.kind(), EventKind::SimpleKey | EventKind::Newline)
        {
            let start = if event.kind() == EventKind::Newline {
                event.span().end()
            } else {
                event.span().start()
            };
            let from = lexed.partition_point(|token| token.span().start() < start);
            let rest = lexed.get(from..).expect("partition within the input");
            let length = rest
                .iter()
                .take_while(|token| !matches!(token.kind(), TokenKind::Equals | TokenKind::Newline))
                .count();
            let tail = rest.get(..length).expect("key ends within the input");
            keys.clear();
            parser::parse_key(
                tail,
                &mut |part: Event| keys.push_back(part),
                &mut |_: ParseError| {},
            );
        }
        let next = if keys.front().is_some_and(|part| part.span() == event.span()) {
            keys.pop_front().unwrap_or(event)
        } else {
            event
        };
        recorder.receive(next);
    };
    let mut guard = RecursionGuard::new(
        &mut receive,
        u32::try_from(MAX_NESTING).expect("small limit"),
    );
    parser::parse_document(&lexed, &mut guard, &mut |_: ParseError| {});
    recorder.events
}
