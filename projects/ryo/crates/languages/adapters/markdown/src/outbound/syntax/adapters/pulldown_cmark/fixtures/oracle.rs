//! Independent code-literal comparison and mdast projection of the adapter's tree.

use super::super::constants::OPTIONS;
use super::walk::{self, Shape};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::{Cell, OracleRows};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use ryo_language::Element;
use ryo_language::ElementForm;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::TreeReadServicePort as TreeRead;

/// Read inline and block code from library events without using the adapter's tree or decoder.
fn code_values(text: &str) -> Vec<String> {
    let mut code = Vec::new();
    let mut block = None;
    for event in Parser::new_ext(text, OPTIONS) {
        match event {
            Event::Code(value) => code.push(value.into_string()),
            Event::Start(Tag::CodeBlock(_)) => block = Some(String::new()),
            Event::End(TagEnd::CodeBlock) => {
                if let Some(value) = block.take() {
                    code.push(value);
                }
            }
            Event::Text(value) => {
                if let Some(body) = &mut block {
                    body.push_str(&value);
                }
            }
            Event::Start(_)
            | Event::End(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::Html(_)
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::Rule
            | Event::TaskListMarker(_) => {}
        }
    }
    code.sort_unstable();
    code
}

/// Compare the multiset of decoded code values with the literal relation.
#[must_use = "returns independent code decoding discrepancies"]
pub(crate) fn oracle(text: &str, rows: &OracleRows) -> Vec<String> {
    let expected = code_values(text);
    let mut actual = Vec::new();
    let mut differences = Vec::new();
    for relation in &rows.0 {
        if relation.relation != Relation::StringLiteral {
            continue;
        }
        for row in &relation.rows {
            if let [
                Cell::Node(_),
                Cell::Node(_),
                Cell::Name(value),
                Cell::File(_),
                Cell::Span(..),
                Cell::Flag(false),
            ] = row.as_slice()
            {
                actual.push(value.clone());
            } else {
                differences.push(format!("malformed Markdown literal {row:?}"));
            }
        }
    }
    actual.sort_unstable();
    if expected != actual {
        differences.push(format!(
            "parser code {expected:?}, observed literals {actual:?}"
        ));
    }
    differences
}

/// The nodes under `at`, each written `kind(held held)`, its tokens left out.
pub(in super::super) fn nesting(elements: &impl TreeRead, at: Position) -> String {
    let held: Vec<String> = Element::from((elements.as_ref(), at))
        .children
        .iter()
        .copied()
        .filter(|each| elements.form_of(*each) != ElementForm::Token)
        .map(|each| nesting(elements, each))
        .collect();
    let name = <&str>::from(types::kind_name(types::kind_of(
        Element::from((elements.as_ref(), at)).kind,
    )));
    if held.is_empty() {
        name.to_owned()
    } else {
        format!("{name}({})", held.join(" "))
    }
}

/// The type mdast gives a kind of our trees; nothing for the kinds mdast has no node for (tokens, markup, the task marks).
fn mdast_name(kind: Kind) -> Option<String> {
    match kind {
        Kind::Node(_) => {
            let mut camel = String::new();
            let mut upper = false;
            for each in <&str>::from(types::kind_name(kind)).chars() {
                if each == '-' {
                    upper = true;
                } else if upper {
                    camel.push(each.to_ascii_uppercase());
                    upper = false;
                } else {
                    camel.push(each);
                }
            }
            Some(camel)
        }
        Kind::Token(Token::LineEnding) => Some("text".to_owned()),
        Kind::Extra(Extra::Yaml) => Some("yaml".to_owned()),
        Kind::Extra(Extra::Toml) => Some("toml".to_owned()),
        Kind::Extra(Extra::Math) => Some("math".to_owned()),
        Kind::Extra(Extra::InlineMath) => Some("inlineMath".to_owned()),
        Kind::Extra(
            Extra::Markup
            | Extra::TaskChecked
            | Extra::TaskUnchecked
            | Extra::DefinitionList
            | Extra::DefinitionListTitle
            | Extra::DefinitionListDefinition
            | Extra::Superscript
            | Extra::Subscript
            | Extra::Error
            | Extra::Section,
        )
        | Kind::Token(Token::Whitespace | Token::CodeFlowValue | Token::HtmlFlowData) => None,
    }
}

/// Whether the element at `at` is part of a line of text: what mdast puts in a paragraph.
fn is_phrasing(elements: &impl TreeRead, at: Position) -> bool {
    match types::kind_of(Element::from((elements.as_ref(), at)).kind) {
        Kind::Node(
            Node::Text
            | Node::Emphasis
            | Node::Strong
            | Node::Delete
            | Node::Link
            | Node::LinkReference
            | Node::Image
            | Node::ImageReference
            | Node::InlineCode
            | Node::Break
            | Node::FootnoteReference,
        )
        | Kind::Extra(Extra::InlineMath)
        | Kind::Token(Token::LineEnding) => true,
        Kind::Node(Node::Html) => elements.form_of(at) == ElementForm::Token,
        Kind::Node(
            Node::Root
            | Node::Paragraph
            | Node::Heading
            | Node::Blockquote
            | Node::Code
            | Node::List
            | Node::ListItem
            | Node::FootnoteDefinition
            | Node::Table
            | Node::TableRow
            | Node::TableCell
            | Node::Definition
            | Node::ThematicBreak,
        )
        | Kind::Token(Token::Whitespace | Token::CodeFlowValue | Token::HtmlFlowData)
        | Kind::Extra(
            Extra::Markup
            | Extra::Yaml
            | Extra::Toml
            | Extra::Math
            | Extra::TaskChecked
            | Extra::TaskUnchecked
            | Extra::DefinitionList
            | Extra::DefinitionListTitle
            | Extra::DefinitionListDefinition
            | Extra::Superscript
            | Extra::Subscript
            | Extra::Error
            | Extra::Section,
        ) => false,
    }
}

/// Our tree at `at` projected onto mdast.
fn project(elements: &impl TreeRead, at: Position, out: &mut Vec<Shape>) {
    let kind = types::kind_of(Element::from((elements.as_ref(), at)).kind);
    let Some(name) = mdast_name(kind) else {
        return;
    };
    let mut children: Vec<Shape> = Vec::new();
    if matches!(
        kind,
        Kind::Node(Node::Image | Node::ImageReference) | Kind::Extra(Extra::Yaml | Extra::Toml)
    ) {
        out.push(walk::shape(&name, children));
        return;
    }
    let wraps = matches!(kind, Kind::Node(Node::ListItem | Node::FootnoteDefinition));
    let mut lines: Vec<Shape> = Vec::new();
    for each in held(elements, at) {
        let mut one = Vec::new();
        project(elements, each, &mut one);
        if wraps && is_phrasing(elements, each) {
            lines.append(&mut one);
            continue;
        }
        if !one.is_empty() {
            if !lines.is_empty() {
                children.push(walk::shape("paragraph", std::mem::take(&mut lines)));
            }
            children.append(&mut one);
        }
    }
    if !lines.is_empty() {
        children.push(walk::shape("paragraph", lines));
    }
    out.push(Shape { name, children });
}

/// The elements under `at` as mdast holds them: mdast has no section, so the elements a section holds are held by what holds it.
fn held(elements: &impl TreeRead, at: Position) -> Vec<Position> {
    let mut found = Vec::new();
    for each in Element::from((elements.as_ref(), at))
        .children
        .iter()
        .copied()
    {
        if types::kind_of(Element::from((elements.as_ref(), each)).kind)
            == Kind::Extra(Extra::Section)
        {
            found.extend(held(elements, each));
        } else {
            found.push(each);
        }
    }
    found
}

/// The adapter tree, projected onto mdast.
pub(in super::super) fn projected(elements: &impl TreeRead) -> Option<Shape> {
    let mut out = Vec::new();
    project(elements, Position::from(0_u32), &mut out);
    out.pop().map(joined)
}

/// The shape with adjacent `text` nodes joined into one, at every depth.
fn joined(node: Shape) -> Shape {
    let mut children: Vec<Shape> = Vec::new();
    for child in node.children.into_iter().map(joined) {
        let after_text = children.last().is_some_and(|last| last.name == "text");
        if !(after_text && child.name == "text") {
            children.push(child);
        }
    }
    Shape {
        name: node.name,
        children,
    }
}
