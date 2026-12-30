//! The JSON provider owns dialects, logical fields and syntax facts. One
//! forward scanner emits all events. No provider inspects a rule name.
use super::plan::Program;
use super::routing::{Event, Facts, Value};
use super::service::Session;
use super::shape::{Fold, Operand};
use super::values::Values;
use std::cell::OnceCell;
use std::io::{self, Read, Write};
use std::path::Path;
use stream_proof::interface::Span;
use stream_proof::outbound::events::adapters::json::{Events, scan};
use stream_proof::outbound::findings::adapters::journal::Records;

#[inline]
pub fn kind(name: &str) -> Option<usize> {
    Some(match name {
        "member" => 0,
        "string" => 1,
        "object" => 2,
        "array" => 3,
        "number" => 4,
        "boolean" => 5,
        "null" => 6,
        "string-lit" => 7,
        "json-text" => 8,
        _ => return None,
    })
}
pub struct Source<'a, W: Records> {
    session: Session<'a, W>,
    parents: Vec<Container>,
    pointer: String,
    qualified: bool,
    tokens: bool,
    values: Values,
    end: u64,
}
struct Container {
    base: usize,
    index: usize,
    map: bool,
}
struct Fact<'a> {
    raw: &'a str,
    text: Option<&'a str>,
    pointer: &'a str,
    order: OnceCell<Option<[u8; 17]>>,
}
impl Facts for Fact<'_> {
    fn read(&self, property: &str) -> Value<'_> {
        match property {
            "Text" => Value::Text(self.raw),
            "StringDecoded" | "StaticName" => Value::Text(self.text.unwrap_or(self.raw)),
            "QualifiedName" => Value::Text(self.pointer),
            "ExpressionKey" => Value::Deferred,
            "NumericFloat" => Value::Number(i64::from(self.raw.contains(['.', 'E', 'e']))),
            "NumericValue" => self.raw.parse().map_or(Value::Missing, Value::Number),
            "NumericDigits" => Value::Text(self.raw),
            "NumericOrder" => self
                .order
                .get_or_init(|| order(self.raw))
                .as_ref()
                .and_then(|s| std::str::from_utf8(s).ok())
                .map_or(Value::Missing, Value::Text),
            _ => Value::Missing,
        }
    }
}

fn supported(kind: &str, prop: &str, number: bool) -> bool {
    match prop {
        "NumericValue" | "NumericFloat" => number && kind == "number",
        "NumericDigits" | "NumericOrder" => !number && kind == "number",
        "StaticName" => {
            !number && matches!(kind, "member" | "boolean" | "string" | "number" | "null")
        }
        "StringDecoded" => !number && kind == "string",
        "QualifiedName" => !number && kind != "json-text",
        "Text" => {
            !number
                && matches!(
                    kind,
                    "string-lit" | "string" | "boolean" | "number" | "null"
                )
        }
        _ => false,
    }
}
pub fn validate(plan: &Program) -> io::Result<()> {
    plan.paths.iter().try_for_each(|path| {
        let sel = &path.gate.selector;
        if sel
            .field
            .as_deref()
            .is_some_and(|f| !matches!(f, "name" | "value"))
        {
            return Err(io::Error::other("unsupported field"));
        }
        sel.kinds
            .iter()
            .try_for_each(|k| validate_kind(plan, path, k))
    })
}

fn validate_kind(plan: &Program, path: &super::plan::Path, k: &str) -> io::Result<()> {
    let sel = &path.gate.selector;
    if sel.token != (k == "string-lit")
        || sel
            .tests
            .iter()
            .any(|t| !supported(k, &t.property, matches!(t.rhs, Operand::Number(_))))
    {
        return Err(io::Error::other("unsupported syntax fact"));
    }
    for &id in &path.actions {
        let action = &plan.actions[id];
        let valid = match &action.fold {
            Fold::Distinct(p) if p == "ExpressionKey" => matches!(
                k,
                "object" | "array" | "string" | "number" | "boolean" | "null"
            ),
            Fold::Distinct(p) | Fold::Prior(p) | Fold::Previous(p, _) => supported(k, p, false),
            _ => true,
        };
        if !valid
            || action
                .capture
                .as_ref()
                .is_some_and(|(_, p)| !supported(k, p, false))
        {
            return Err(io::Error::other("unsupported history or join property"));
        }
    }
    Ok(())
}

pub fn run(plan: &Program, path: &Path, input: impl Read, writer: impl Records) -> io::Result<()> {
    let mut doc = Source {
        session: Session::new(plan, path, writer)?,
        parents: Vec::new(),
        pointer: String::new(),
        values: Values::default(),
        end: 0,
        qualified: plan
            .paths
            .iter()
            .flat_map(|p| &p.gate.selector.tests)
            .any(|t| t.property == "QualifiedName"),
        tokens: plan.paths.iter().any(|p| p.gate.selector.token),
    };
    doc.enter("json-text", None, 0, "", None)?;
    scan(input, dialect(path)?, &mut doc)?;
    doc.session.leave(doc.end, None)?;
    doc.session.output.commit()
}

impl<W: Records> Source<'_, W> {
    fn enter(
        &mut self,
        kind: &'static str,
        field: Option<&'static str>,
        start: u64,
        raw: &str,
        text: Option<&str>,
    ) -> io::Result<bool> {
        self.session.enter(Event {
            index: self::kind(kind).expect("known provider kind"),
            kind,
            field,
            token: kind == "string-lit",
            start,
            facts: &Fact {
                raw,
                text,
                pointer: &self.pointer,
                order: OnceCell::new(),
            },
        })
    }
    fn field(&mut self) -> Option<&'static str> {
        if let Some(p) = self.parents.last_mut()
            && !p.map
        {
            if self.qualified {
                use std::fmt::Write;
                write!(self.pointer, "/{}", p.index).unwrap();
                p.index += 1;
            }
            return None;
        }
        Some("value")
    }
    fn finish(&mut self, end: u64) -> io::Result<()> {
        self.end = end;
        if let Some(p) = self.parents.last() {
            self.pointer.truncate(p.base);
            if p.map {
                self.session.leave(end, None)?;
            }
        }
        Ok(())
    }
    fn token(&mut self, raw: &str, span: Span) -> io::Result<()> {
        if self.tokens {
            self.enter("string-lit", None, span.start, raw, None)?;
            self.session.leave(span.end, None)?;
        }
        Ok(())
    }
}
impl<W: Records> Events for Source<'_, W> {
    fn physical_line(&mut self, indent: &str) {
        self.session.output.physical_line(indent);
    }
    fn space(&mut self, byte: u8) {
        self.session.output.space(byte);
    }
    fn punctuation(&mut self, byte: u8) {
        match byte {
            b'[' => self.session.output.open(),
            b']' => self.session.output.close(),
            _ => self.session.output.content(),
        }
    }
    fn open(&mut self, map: bool, offset: u64) -> io::Result<()> {
        let field = self.field();
        let requested = self.enter(
            if map { "object" } else { "array" },
            field,
            offset,
            "",
            None,
        )?;
        self.values.open(map, requested);
        self.parents.push(Container {
            base: self.pointer.len(),
            index: 0,
            map,
        });
        Ok(())
    }
    fn close(&mut self, end: u64) -> io::Result<()> {
        self.parents.pop();
        self.session.leave(end, self.values.close()?)?;
        self.finish(end)
    }
    fn key(&mut self, text: &str, raw: &str, span: Span) -> io::Result<()> {
        self.session.output.content();
        self.values.name(text)?;
        if self.qualified {
            self.pointer.push('/');
            if text.contains(['~', '/']) {
                for c in text.chars() {
                    match c {
                        '~' => self.pointer.push_str("~0"),
                        '/' => self.pointer.push_str("~1"),
                        _ => self.pointer.push(c),
                    }
                }
            } else {
                self.pointer.push_str(text);
            }
        }
        self.enter("member", None, span.start, raw, Some(text))?;
        if !self.tokens && !self.session.observes(kind("string").unwrap()) {
            return Ok(());
        }
        self.enter("string", Some("name"), span.start, raw, Some(text))?;
        self.token(raw, span)?;
        self.session.leave(span.end, None)
    }
    fn scalar(&mut self, raw: &str, text: Option<&str>, span: Span) -> io::Result<()> {
        self.session.output.content();
        let kind = if text.is_some() {
            "string"
        } else {
            match raw {
                "true" | "false" => "boolean",
                "null" => "null",
                _ => "number",
            }
        };
        let field = self.field();
        if !(self.tokens && text.is_some()) && !self.session.observes(self::kind(kind).unwrap()) {
            self.values.scalar(raw, text, false)?;
            return self.finish(span.end);
        }
        let requested = self.enter(kind, field, span.start, raw, text)?;
        if text.is_some() {
            self.token(raw, span)?;
        }
        self.session
            .leave(span.end, self.values.scalar(raw, text, requested)?)?;
        self.finish(span.end)
    }
    fn comment(&mut self, body: &str, span: Span) -> io::Result<()> {
        self.session.output.comment(body, span)
    }
    fn newline(&mut self, offset: u64) -> io::Result<()> {
        self.session.output.newline(offset);
        Ok(())
    }
}
fn dialect(path: &Path) -> io::Result<bool> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let config = name.as_bytes().get(..8).is_some_and(|prefix| {
        prefix.eq_ignore_ascii_case(b"tsconfig") || prefix.eq_ignore_ascii_case(b"jsconfig")
    });
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    if ext.eq_ignore_ascii_case("jsonc")
        || ext.eq_ignore_ascii_case("code-workspace")
        || (config && ext.eq_ignore_ascii_case("json"))
    {
        Ok(true)
    } else if ["json", "geojson", "topojson", "webmanifest"]
        .iter()
        .any(|s| ext.eq_ignore_ascii_case(s))
    {
        Ok(false)
    } else {
        Err(io::Error::other("unknown document dialect"))
    }
}

fn order(raw: &str) -> Option<[u8; 17]> {
    let mut buf = [0; 17];
    let n = raw.parse::<f64>().ok()?;
    let bits = if n == 0.0 { 0 } else { n.to_bits() };
    let sign = 1_u64 << 63;
    let ordered = if bits & sign == 0 { bits ^ sign } else { !bits };
    write!(&mut buf[..], "f{ordered:016x}").ok()?;
    Some(buf)
}
