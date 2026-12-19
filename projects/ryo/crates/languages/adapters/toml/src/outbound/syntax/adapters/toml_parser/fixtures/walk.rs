//! The library's own tree of a file, walked in the language's kinds: what the shape rail of the conformance holds our tree to.
//! `toml_parser` gives no tree, only a stream of events (`events`), every byte of the file in one of them, so its tree is read from
//! them in passes that share nothing with the adapter's one.

use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::{Leafness, Walked};
use ryo_language::Offset;
use std::collections::VecDeque;
use toml_parser::decoder::{Encoding, ScalarKind};
use toml_parser::lexer::TokenKind;
use toml_parser::parser::{self, Event, EventKind, RecursionGuard};
use toml_parser::{ParseError, Raw, Source, Span};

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
enum Role {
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
struct Recorded {
    /// What the event is to the constructs of TOML.
    role: Role,
    /// The kind of the event's token.
    kind: Kind,
    /// The offset of the event's first byte.
    start: Offset,
    /// The offset just past the event's last byte.
    end: Offset,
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
fn events(text: &str) -> Vec<Recorded> {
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

/// A construct of TOML the events make: its kind, its bytes, and the construct it is in (none for the document) at what depth.
struct Construct {
    /// What construct it is.
    kind: Kind,
    /// Where its first event starts.
    start: Offset,
    /// Where the last event it holds ends.
    end: Offset,
    /// The construct it is in, by its place among those made; none for the document.
    parent: Option<usize>,
    /// How many constructs were open, itself included, when it was opened.
    depth: usize,
}

/// The constructs the events make, in the order they are opened, and those still open.
#[derive(Default)]
struct Constructs {
    /// Every construct made so far, in the order they were opened.
    made: Vec<Construct>,
    /// The constructs still open, by their place among those made, the innermost last.
    open: Vec<usize>,
}

impl Constructs {
    /// The kind of the innermost construct open: the document when none is.
    fn top(&self) -> Kind {
        self.open
            .last()
            .and_then(|at| self.made.get(*at))
            .map_or(Kind::Node(Node::Toml), |top| top.kind)
    }

    /// Opens a construct of `kind` at `at`, inside the innermost one open.
    fn open(&mut self, kind: Kind, at: Offset) {
        let parent = self.open.last().copied();
        self.open.push(self.made.len());
        self.made.push(Construct {
            kind,
            start: at,
            end: at,
            parent,
            depth: self.open.len(),
        });
    }

    /// Closes the innermost construct open.
    fn close(&mut self) {
        let _: Option<usize> = self.open.pop();
    }

    /// Closes the key, and the key-value it is in, of an entry that ends before its value.
    fn end_entry(&mut self) {
        for kind in [Kind::Node(Node::Key), Kind::Node(Node::Keyval)] {
            if self.top() == kind {
                self.close();
            }
        }
    }

    /// Takes the piece `event` into every construct open: a key holds only its parts and the dots between them.
    fn hold(&mut self, event: &Recorded) {
        let key_piece = matches!(event.role, Role::KeyPart | Role::KeyDot);
        for at in &self.open {
            if let Some(each) = self.made.get_mut(*at)
                && (each.kind != Kind::Node(Node::Key) || key_piece)
            {
                each.end = each.end.max(event.end);
            }
        }
    }
}

/// The constructs of `events`, in the order they are opened, and for each event the construct it comes in (none for the document).
fn constructs(events: &[Recorded]) -> (Vec<Construct>, Vec<Option<usize>>) {
    let mut made = Constructs::default();
    let mut homes = Vec::with_capacity(events.len());
    let mut header = false;
    for event in events {
        match event.role {
            Role::HeaderOpen(kind) => {
                made.open.clear();
                made.open(kind, event.start);
                header = true;
            }
            Role::HeaderClose | Role::Equals => {
                if made.top() == Kind::Node(Node::Key) {
                    made.close();
                }
                header &= event.role != Role::HeaderClose;
            }
            Role::KeyPart if made.top() != Kind::Node(Node::Key) => {
                if !header {
                    made.open(Kind::Node(Node::Keyval), event.start);
                }
                made.open(Kind::Node(Node::Key), event.start);
            }
            Role::Ends | Role::Close(_) => made.end_entry(),
            Role::Open(kind) => {
                made.hold(event);
                made.open(kind, event.start);
            }
            Role::KeyPart | Role::KeyDot | Role::Value | Role::Plain => {}
        }
        if !matches!(event.role, Role::Open(_)) {
            made.hold(event);
        }
        homes.push(made.open.last().copied());
        if let Role::Close(kind) = event.role
            && made.top() == kind
        {
            made.close();
        }
        // A value ends the key-value it is the value of.
        if matches!(event.role, Role::Close(_) | Role::Value)
            && made.top() == Kind::Node(Node::Keyval)
        {
            made.close();
        }
    }
    (made.made, homes)
}

/// A token of kind `kind` over `start..end`.
fn token(kind: Kind, start: Offset, end: Offset) -> Walked {
    Walked {
        kind: types::kind_bits(kind),
        leaf: Leafness::Token,
        start,
        end,
        children: Vec::new(),
    }
}

/// The tokens of `events`, each with the event it is from (none for bytes no event spans), in the order of the file.
fn tokens(events: &[Recorded], length: Offset) -> Vec<(Walked, Option<usize>)> {
    let mut pieces = Vec::new();
    let mut end = Offset::from(0_u32);
    let put = |at: usize, into: &mut Vec<(Walked, Option<usize>)>, reached: &mut Offset| {
        if let Some(event) = events.get(at) {
            let start = event.start.max(*reached);
            if start > *reached {
                into.push((token(Kind::Extra(Extra::Error), *reached, start), None));
            }
            *reached = event.end.max(start);
            into.push((token(event.kind, start, *reached), Some(at)));
        }
    };
    let mut waiting: Option<usize> = None;
    for (at, event) in events.iter().enumerate() {
        if event.start == event.end {
            if let Some(before) = waiting.replace(at) {
                put(before, &mut pieces, &mut end);
            }
            continue;
        }
        if let Some(before) = waiting.take_if(|before| {
            events
                .get(*before)
                .is_some_and(|empty| empty.start <= event.start)
        }) {
            put(before, &mut pieces, &mut end);
        }
        put(at, &mut pieces, &mut end);
    }
    if let Some(before) = waiting {
        put(before, &mut pieces, &mut end);
    }
    if end < length {
        pieces.push((token(Kind::Extra(Extra::Error), end, length), None));
    }
    pieces
}

/// Puts `piece` among `pieces` in the order of the file: before the first that starts after it, or that starts where it does and
/// spans bytes.
fn insert(pieces: &mut Vec<Walked>, piece: Walked) {
    let at = pieces
        .iter()
        .position(|each| {
            each.start > piece.start || (each.start == piece.start && each.end > each.start)
        })
        .unwrap_or(pieces.len());
    pieces.insert(at, piece);
}

/// The library's tree of `text`.
#[must_use = "returns the independent library tree shape for TOML source"]
pub(crate) fn walked(text: &str) -> Walked {
    let events = events(text);
    let length = Offset::from(u32::try_from(text.len()).unwrap_or(u32::MAX));
    let (made, homes) = constructs(&events);
    // The pieces under each construct, the document's first.
    let mut under: Vec<Vec<Walked>> = std::iter::repeat_with(Vec::new)
        .take(made.len() + 1)
        .collect();
    for (piece, from) in tokens(&events, length) {
        let home = from.and_then(|at| homes.get(at).copied().flatten());
        // An empty token has no bytes to be placed by: it is in the construct the parser gave it in. Any other is in the deepest
        // construct whose bytes hold it.
        let target = match home {
            Some(home_idx) if piece.start == piece.end => Some(home_idx),
            Some(_) | None => made
                .iter()
                .enumerate()
                .filter(|(_, each)| each.start <= piece.start && piece.end <= each.end)
                .max_by_key(|(_, each)| each.depth)
                .map(|(at, _)| at),
        };
        if let Some(pieces) = under.get_mut(target.map_or(0, |at| at + 1)) {
            insert(pieces, piece);
        }
    }
    for (at, construct) in made.iter().enumerate().rev() {
        let children = under
            .get_mut(at + 1)
            .map(std::mem::take)
            .unwrap_or_default();
        let node = Walked {
            kind: types::kind_bits(construct.kind),
            leaf: Leafness::Node,
            start: construct.start,
            end: construct.end,
            children,
        };
        if let Some(pieces) = under.get_mut(construct.parent.map_or(0, |parent| parent + 1)) {
            insert(pieces, node);
        }
    }
    Walked {
        kind: types::kind_bits(Kind::Node(Node::Toml)),
        leaf: Leafness::Node,
        start: Offset::from(0_u32),
        end: length,
        children: under.into_iter().next().unwrap_or_default(),
    }
}
