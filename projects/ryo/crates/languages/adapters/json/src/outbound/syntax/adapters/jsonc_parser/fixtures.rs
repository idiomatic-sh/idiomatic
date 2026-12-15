//! What the tests hold the `jsonc_parser` adapter to: standard tree projection, independent
//! library tree walk, and independent `serde_json` oracle.

pub(crate) mod oracle;
pub(crate) mod walk;

use crate::domain::syntax::types::Kind;
use ryo_language::{FileColumns, Position};

/// One piece of a tree held to the standard's: its rule's name, the bytes it spans and the pieces under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    /// Grammar rule or kind name.
    name: String,
    /// Inclusive start byte offset.
    start: u32,
    /// Exclusive end byte offset.
    end: u32,
    /// Child pieces in source order.
    under: Vec<Shape>,
}

/// Constructs a leaf `Shape` with no children.
fn leaf(name: &str, start: u32, end: u32) -> Shape {
    Shape {
        name: name.to_owned(),
        start,
        end,
        under: Vec::new(),
    }
}

/// A piece with the white space left out of it and its bytes those from its first to its last piece
/// that is not white space: the standard's separators own the white space around them (and its
/// `end-object` the white space after a document's last value), where our trees leave it to the
/// piece around, so the two are compared by what they hold.
pub(super) fn bare(mut piece: Shape) -> Shape {
    piece.under = piece
        .under
        .into_iter()
        .filter(|each| each.name != "ws")
        .map(bare)
        .collect();
    if let (Some(first), Some(last)) = (piece.under.first(), piece.under.last()) {
        (piece.start, piece.end) = (first.start, last.end);
    }
    piece
}

/// What the dump printed, read back: `<rule> <start>-<end>` a line, a rule's parts indented one
/// more than it. Nothing when the text is no dump.
pub(super) fn dumped(dump: &str) -> Option<Shape> {
    let mut open: Vec<(usize, Shape)> = Vec::new();
    let mut root = None;
    let close = |stack: &mut Vec<(usize, Shape)>, built: &mut Option<Shape>| {
        let (_, done) = stack.pop()?;
        match stack.last_mut() {
            Some((_, parent)) => parent.under.push(done),
            None => *built = Some(done),
        }
        Some(())
    };
    for line in dump.lines() {
        let text = line.trim_start();
        let depth = line.len() - text.len();
        let (name, span) = text.split_once(' ')?;
        let (start, end) = span.split_once('-')?;
        while open.last().is_some_and(|(at, _)| *at >= depth) {
            close(&mut open, &mut root)?;
        }
        open.push((depth, leaf(name, start.parse().ok()?, end.parse().ok()?)));
    }
    while !open.is_empty() {
        close(&mut open, &mut root)?;
    }
    root
}

/// The standard's rule `raw` as the kinds of the language: a rule the language has a node for is
/// that node; one it has a token for is that token, in the bytes its parts leave; any other rule
/// (`value`) is only the way to its parts.
pub(super) fn onto(raw: &Shape, out: &mut Vec<Shape>) {
    match crate::fixtures::kinds::all()
        .find(|each| <&str>::from(ryo_language::NameText::from(*each)) == raw.name)
    {
        Some(Kind::Node(_)) => {
            let mut under = Vec::new();
            for each in &raw.under {
                onto(each, &mut under);
            }
            out.push(Shape {
                under,
                ..leaf(&raw.name, raw.start, raw.end)
            });
        }
        Some(Kind::Token(_) | Kind::Extra(_)) => {
            let mut cursor = raw.start;
            for each in &raw.under {
                if each.start > cursor {
                    out.push(leaf(&raw.name, cursor, each.start));
                }
                onto(each, out);
                cursor = each.end;
            }
            if cursor < raw.end {
                out.push(leaf(&raw.name, cursor, raw.end));
            }
        }
        None => {
            for each in &raw.under {
                onto(each, out);
            }
        }
    }
}

/// Our tree at `at` as the standard has it.
pub(super) fn ours(elements: &FileColumns, at: Position, out: &mut Vec<Shape>) {
    let kind = Kind::from(ryo_language::Element::from((elements, at)).kind);
    let mut under = Vec::new();
    for &each in ryo_language::Element::from((elements, at)).children {
        ours(elements, each, &mut under);
    }
    let span = ryo_language::Element::from((elements, at)).span;
    out.push(Shape {
        under,
        ..leaf(
            <&str>::from(ryo_language::NameText::from(kind)),
            u32::from(span.start),
            u32::from(span.end),
        )
    });
}

/// What differs between our tree and the standard's, the first place found; nothing when they agree.
pub(super) fn differences(ours: &Shape, theirs: &Shape, path: &str) -> Option<String> {
    let here = format!("{path}/{}", ours.name);
    if (&ours.name, ours.start, ours.end) != (&theirs.name, theirs.start, theirs.end) {
        return Some(format!(
            "{here}: we have `{} {}-{}`, the standard has `{} {}-{}`",
            ours.name, ours.start, ours.end, theirs.name, theirs.start, theirs.end
        ));
    }
    ours.under
        .iter()
        .zip(&theirs.under)
        .find_map(|(mine, yours)| differences(mine, yours, &here))
        .or_else(|| {
            (ours.under.len() != theirs.under.len()).then(|| {
                format!(
                    "{here}: we have {} pieces, the standard has {}",
                    ours.under.len(),
                    theirs.under.len()
                )
            })
        })
}

/// The reader swap must preserve the complete tree, including UTF-8 key boundaries.
pub(super) fn unicode_member() -> Vec<(Kind, String)> {
    use crate::domain::nodes::types::Node;
    use crate::domain::tokens::types::Token;
    let object = r#"{"café":[true,1]}"#;
    [
        (Kind::Node(Node::JsonText), object),
        (Kind::Node(Node::Object), object),
        (Kind::Token(Token::BeginObject), "{"),
        (Kind::Node(Node::Member), r#""café":[true,1]"#),
        (Kind::Token(Token::String), r#""café""#),
        (Kind::Token(Token::NameSeparator), ":"),
        (Kind::Node(Node::Array), "[true,1]"),
        (Kind::Token(Token::BeginArray), "["),
        (Kind::Token(Token::True), "true"),
        (Kind::Token(Token::ValueSeparator), ","),
        (Kind::Token(Token::Number), "1"),
        (Kind::Token(Token::EndArray), "]"),
        (Kind::Token(Token::EndObject), "}"),
    ]
    .map(|(kind, text)| (kind, text.to_owned()))
    .into()
}

/// The recording view must preserve the original escaped source in the tree.
pub(super) fn escaped_value() -> Vec<(Kind, String)> {
    use crate::domain::nodes::types::Node;
    use crate::domain::tokens::types::Token;
    let object = r#"{"k":"a\nb","n":7}"#;
    [
        (Kind::Node(Node::JsonText), object),
        (Kind::Node(Node::Object), object),
        (Kind::Token(Token::BeginObject), "{"),
        (Kind::Node(Node::Member), r#""k":"a\nb""#),
        (Kind::Token(Token::String), r#""k""#),
        (Kind::Token(Token::NameSeparator), ":"),
        (Kind::Token(Token::String), r#""a\nb""#),
        (Kind::Token(Token::ValueSeparator), ","),
        (Kind::Node(Node::Member), r#""n":7"#),
        (Kind::Token(Token::String), r#""n""#),
        (Kind::Token(Token::NameSeparator), ":"),
        (Kind::Token(Token::Number), "7"),
        (Kind::Token(Token::EndObject), "}"),
    ]
    .map(|(kind, text)| (kind, text.to_owned()))
    .into()
}
