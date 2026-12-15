//! Independent CSS expectations from cssparser comments and pinned tinycss2 trees.
use crate::fixtures::contract::OracleRows;
use cssparser::{ParseError, Parser, Token};
use ryo_language::Relation;
use std::path::{Path, PathBuf};

/// Collects every top-level comment text `cssparser` tokenizes in `text`.
fn collect_comments(parser: &mut Parser<'_>, out: &mut Vec<String>) {
    while let Ok(token) = parser.next_including_whitespace_and_comments().cloned() {
        match token {
            Token::Comment(body) => out.push(body.to_owned()),
            Token::Function(_)
            | Token::ParenthesisBlock
            | Token::SquareBracketBlock
            | Token::CurlyBracketBlock => {
                if parser
                    .parse_nested_block(|inner| -> Result<(), ParseError<()>> {
                        collect_comments(inner, out);
                        Ok(())
                    })
                    .is_err()
                {}
            }
            Token::Ident(_)
            | Token::AtKeyword(_)
            | Token::Hash(_)
            | Token::IDHash(_)
            | Token::QuotedString(_)
            | Token::UnquotedUrl(_)
            | Token::Delim(_)
            | Token::Number { .. }
            | Token::Percentage { .. }
            | Token::Dimension { .. }
            | Token::WhiteSpace(_)
            | Token::Colon
            | Token::Semicolon
            | Token::Comma
            | Token::IncludeMatch
            | Token::DashMatch
            | Token::PrefixMatch
            | Token::SuffixMatch
            | Token::SubstringMatch
            | Token::CDO
            | Token::CDC
            | Token::BadUrl(_)
            | Token::BadString(_)
            | Token::CloseParenthesis
            | Token::CloseSquareBracket
            | Token::CloseCurlyBracket => {}
        }
    }
}

/// What the library reads in `text` that `rows` do not say: the differences, none when the rows agree.
pub(crate) fn oracle(text: &str, rows: &OracleRows) -> Vec<String> {
    let mut parser = Parser::new(text);
    let mut comments = Vec::new();
    collect_comments(&mut parser, &mut comments);
    let mut diffs = Vec::new();
    let seen = rows.of(Relation::Comment).len();
    if comments.len() != seen {
        diffs.push(format!(
            "comment count mismatch: cssparser found {}, rows had {seen}",
            comments.len()
        ));
    }
    diffs
}

/// The trees pinned below `standard`, each with the file it was printed for, sorted.
pub(in super::super) fn pinned(standard: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let mut found = Vec::new();
    let mut folders = vec![standard.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let entries = std::fs::read_dir(&folder)
            .map_err(|error| format!("cannot list {} ({error})", folder.display()))?;
        for entry in entries {
            let item = entry.map_err(|error| {
                format!("cannot read an entry in {} ({error})", folder.display())
            })?;
            let path = item.path();
            let metadata = path
                .metadata()
                .map_err(|error| format!("cannot inspect {} ({error})", path.display()))?;
            if metadata.is_dir() {
                folders.push(path);
                continue;
            }
            if path.extension().is_some_and(|each| each == "tree")
                && let Ok(below) = path.strip_prefix(standard)
            {
                let input = if below
                    .parent()
                    .is_some_and(|each| each.as_os_str().is_empty())
                {
                    Path::new("relations")
                        .join(below.file_stem().unwrap_or_default())
                        .join("input.css")
                } else {
                    below.with_extension("css")
                };
                // Keep every dump so the reader can report a missing source by path.
                found.push((below.to_path_buf(), input));
            }
        }
    }
    found.sort();
    Ok(found)
}

/// A node or a token of a tree, by its kind's name, with what it holds under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) struct Shape {
    /// The kind's name.
    label: String,
    /// What it holds, in order.
    children: Vec<Shape>,
}

/// Builds a `Shape` node.
pub(in super::super) fn shape(label: &str, children: Vec<Shape>) -> Shape {
    Shape {
        label: label.to_owned(),
        children,
    }
}

/// A line of the tool's print and the lines indented under it.
struct Line {
    /// Trimmed heading of this indented line.
    head: String,
    /// Indented lines directly below this line.
    below: Vec<Line>,
}

/// The standard's token that a `literal` of tinycss2 is, or the two delim-tokens of an attribute matcher.
fn literal(value: &str) -> Vec<Shape> {
    let one = |name: &str| vec![shape(name, Vec::new())];
    match value {
        ":" => one("colon-token"),
        ";" => one("semicolon-token"),
        "," => one("comma-token"),
        "<!--" => one("cdo-token"),
        "-->" => one("cdc-token"),
        "~=" | "|=" | "^=" | "$=" | "*=" | "||" => {
            vec![shape("delim-token", Vec::new()); 2]
        }
        _ => one("delim-token"),
    }
}

/// What a line of the print is in the standard's names, with what is under it.
fn standard_of(line: &Line) -> Vec<Shape> {
    let (word, argument) = line.head.split_once(' ').unwrap_or((&line.head, ""));
    let below = || -> Vec<Shape> { line.below.iter().flat_map(standard_of).collect() };
    let first = |name: &str| {
        let mut children = vec![shape(name, Vec::new())];
        children.extend(below());
        children
    };
    match (word, argument) {
        ("whitespace" | "comment", _) => Vec::new(),
        ("stylesheet" | "qualified-rule", _) => vec![shape(word, below())],
        ("at-rule", _) => vec![shape(word, first("at-keyword-token"))],
        ("function", _) => vec![shape(word, first("function-token"))],
        ("block", "") => first("{-token"),
        ("block", opener) => vec![shape("simple-block", first(&format!("{opener}-token")))],
        ("declaration", name) => {
            let mut children = vec![
                shape("ident-token", Vec::new()),
                shape("colon-token", Vec::new()),
            ];
            children.extend(below());
            if name.ends_with(" important") {
                children.push(shape("important", Vec::new()));
            }
            vec![shape(word, children)]
        }
        ("error", "bad-string" | "bad-url") => {
            vec![shape(&format!("{argument}-token"), Vec::new())]
        }
        ("error", _) => vec![shape("error", Vec::new())],
        ("literal", value) => literal(value),
        (other, _) => vec![shape(&format!("{other}-token"), Vec::new())],
    }
}

/// The tree tinycss2 printed, read back in the standard's names. Nothing when the text is no print.
pub(in super::super) fn dumped(print: &str) -> Option<Shape> {
    let mut open: Vec<(usize, Line)> = Vec::new();
    let mut roots: Vec<Line> = Vec::new();
    for text in print.lines() {
        let depth = (text.len() - text.trim_start().len()) / 2;
        while open.last().is_some_and(|(each, _)| *each >= depth) {
            let (_, done) = open.pop()?;
            match open.last_mut() {
                Some((_, parent)) => parent.below.push(done),
                None => roots.push(done),
            }
        }
        open.push((
            depth,
            Line {
                head: text.trim_start().to_owned(),
                below: Vec::new(),
            },
        ));
    }
    while let Some((_, done)) = open.pop() {
        match open.last_mut() {
            Some((_, parent)) => parent.below.push(done),
            None => roots.push(done),
        }
    }
    let mut root = roots.pop()?;
    if !roots.is_empty() {
        return None;
    }
    if let Some(first) = root
        .below
        .iter()
        .position(|each| !each.head.starts_with("whitespace") && !each.head.starts_with("comment"))
        && root
            .below
            .get(first)
            .is_some_and(|entry| entry.head.eq_ignore_ascii_case("at-rule charset"))
    {
        drop(root.below.remove(first));
    }
    standard_of(&root).pop()
}

/// The first place the two trees differ, with the path to it; nothing when they are the same.
pub(in super::super) fn differences(ours: &Shape, theirs: &Shape, path: &str) -> Option<String> {
    if ours.label != theirs.label {
        return Some(format!(
            "{path}: we have `{}`, the standard has `{}`",
            ours.label, theirs.label
        ));
    }
    let next_path = format!("{path}/{}", ours.label);
    ours.children
        .iter()
        .zip(&theirs.children)
        .enumerate()
        .find_map(|(place, (mine, yours))| {
            differences(mine, yours, &format!("{next_path}[{place}]"))
        })
        .or_else(|| {
            (ours.children.len() != theirs.children.len()).then(|| {
                format!(
                    "{next_path}: we have {} parts, the standard has {}",
                    ours.children.len(),
                    theirs.children.len()
                )
            })
        })
}
