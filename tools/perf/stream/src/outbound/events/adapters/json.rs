//! Forward JSON and JSONC events. The input window retains one unfinished
//! token across reads. The grammar stack holds one continuation per container.

use crate::interface::Span;
use serde::de::IgnoredAny;
use std::borrow::Cow;
use std::io::{self, Read};
use std::mem;
use std::str;

/// All byte offsets refer to the original input, including any initial BOM.
/// Token spans and container ends are exclusive. Text borrows last one event.
pub trait Events {
    /// Delimiters and separators are content for line-scoped directives.
    fn punctuation(&mut self, _byte: u8) {}
    /// First byte of non-newline JSONC whitespace for directive placement.
    fn space(&mut self, _byte: u8) {}
    /// A physical code line for indentation, independent of directive placement.
    fn physical_line(&mut self, _indent: &str) {}
    fn open(&mut self, map: bool, offset: u64) -> io::Result<()>;
    fn close(&mut self, end: u64) -> io::Result<()>;
    fn key(&mut self, text: &str, raw: &str, span: Span) -> io::Result<()>;
    /// Only quoted scalars have decoded text. Numbers retain their full spelling.
    fn scalar(&mut self, raw: &str, text: Option<&str>, span: Span) -> io::Result<()>;
    /// The span includes the delimiters. The body excludes them and preserves whitespace.
    fn comment(&mut self, body: &str, span: Span) -> io::Result<()>;
    /// Index of a line break, including inside a block comment.
    fn newline(&mut self, offset: u64) -> io::Result<()>;
}

#[derive(Clone, Copy)]
enum Expect {
    Value,
    FirstItem,
    FirstKey,
    Key,
    Colon,
    AfterMember,
    AfterItem,
    End,
}

#[derive(Clone, Copy)]
enum Token {
    Quoted,
    Literal,
    Line,
    Block,
}

struct Lexeme<'a> {
    raw: &'a str,
    escaped: bool,
    span: Span,
}

impl<'a> Lexeme<'a> {
    /// Block comments can span lines. Keep their line offsets in source order
    /// without collecting a separate list or scanning single-line bodies.
    fn comment(self) -> (&'a str, impl Iterator<Item = (u64, Option<&'a str>)> + 'a) {
        let block = self.raw.starts_with("/*");
        let end = if block {
            self.raw.len() - 2
        } else {
            self.raw.len()
        };
        let body = &self.raw[2..end];
        let start = self.span.start + 2;
        let multiline = if block { &self.raw[2..] } else { "" };
        (
            body,
            multiline
                .match_indices(['\n', '\r'])
                .filter(move |(i, c)| *c != "\r" || multiline.as_bytes().get(i + 1) != Some(&b'\n'))
                .map(move |(i, _)| {
                    let rest = &multiline[i + 1..];
                    let code = rest.trim_start_matches([' ', '\t', '\x0c']);
                    let indent =
                        (!code.starts_with(['\n', '\r'])).then(|| &rest[..rest.len() - code.len()]);
                    (start + i as u64, indent)
                }),
        )
    }
}

const BLOCK: usize = 64 * 1024;

struct Window<R> {
    source: R,
    bytes: Vec<u8>,
    base: u64,
    start: usize,
    end: usize,
    eof: bool,
    // Index relative to the current token, possibly one past the available
    // bytes when a backslash was the last byte read.
    scanned: usize,
    escaped: bool,
}

#[cold]
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// The driver treats InvalidData as a rejected document. Preserve a reader
/// or sink error with that kind as the cause of a fatal I/O failure.
#[cold]
fn external(error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::InvalidData {
        io::Error::other(error)
    } else {
        error
    }
}

impl<R: Read> Window<R> {
    /// Move an unfinished token at most once, then grow geometrically. Even a
    /// one-byte reader advances the scan without retrying an earlier prefix.
    fn refill(&mut self) -> io::Result<()> {
        if self.start != 0 {
            self.bytes.copy_within(self.start..self.end, 0);
            self.base += self.start as u64;
            self.end -= self.start;
            self.start = 0;
        }
        if self.end == self.bytes.len() {
            self.bytes.resize(self.end * 2, 0);
        }
        let limit = self.bytes.len().min(self.end + BLOCK);
        match self.source.read(&mut self.bytes[self.end..limit]) {
            Ok(0) => self.eof = true,
            Ok(n) => self.end += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Ok(()),
            Err(error) => return Err(external(error)),
        }
        if self.base + self.end as u64 > u64::from(u32::MAX) {
            return Err(io::Error::from(io::ErrorKind::FileTooLarge));
        }
        Ok(())
    }

    /// Scan only newly arrived bytes. An unescaped ASCII delimiter cannot
    /// occur inside a UTF-8 code point, even when a read splits the sequence.
    fn token(&mut self, kind: Token) -> io::Result<Option<Lexeme<'_>>> {
        let bytes = &self.bytes[self.start..self.end];
        let first = match kind {
            Token::Quoted | Token::Literal => 1,
            Token::Line | Token::Block => 2,
        };
        let mut end = None;
        for (i, &byte) in bytes.iter().enumerate().skip(self.scanned.max(first)) {
            match kind {
                Token::Quoted if i < self.scanned => continue,
                Token::Quoted if byte == b'\\' => {
                    self.escaped = true;
                    self.scanned = i + 2;
                    continue;
                }
                Token::Quoted if byte == b'"' => end = Some(i + 1),
                Token::Quoted if byte < b' ' => return Err(invalid("control in JSON string")),
                Token::Literal if !matches!(byte, b'0'..=b'9' | b'a'..=b'z' | b'E' | b'.' | b'+' | b'-') => {
                    end = Some(i)
                }
                Token::Line if matches!(byte, b'\n' | b'\r') => end = Some(i),
                Token::Block if byte == b'/' && i > 2 && bytes[i - 1] == b'*' => end = Some(i + 1),
                _ => continue,
            }
            break;
        }
        let len = match end {
            Some(len) => len,
            None if !self.eof => {
                self.scanned = self.scanned.max(bytes.len());
                return Ok(None);
            }
            None if matches!(kind, Token::Literal | Token::Line) => bytes.len(),
            None => return Err(invalid("unterminated JSON string or comment")),
        };
        let start = self.base + self.start as u64;
        self.start += len;
        self.scanned = 0;
        Ok(Some(Lexeme {
            raw: str::from_utf8(&bytes[..len]).map_err(|_| invalid("invalid UTF-8"))?,
            escaped: mem::take(&mut self.escaped),
            span: Span {
                start,
                end: start + len as u64,
            },
        }))
    }
}

fn jsonc_space(bytes: &[u8]) -> io::Result<usize> {
    let width = match bytes[0] {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => return Err(invalid("invalid JSONC whitespace")),
    };
    let ch = bytes
        .get(..width)
        .ok_or_else(|| invalid("incomplete UTF-8"))?;
    let text = str::from_utf8(ch).map_err(|_| invalid("invalid UTF-8"))?;
    if text.starts_with(char::is_whitespace) {
        Ok(width)
    } else {
        Err(invalid("unexpected character outside JSON value"))
    }
}

/// Scan one complete document. The caller can commit provisional results only
/// after success. InvalidData is reserved for syntax errors. Reader and sink
/// failures propagate, wrapped in Other if their original kind was InvalidData.
pub fn scan(input: impl Read, jsonc: bool, sink: &mut impl Events) -> io::Result<()> {
    use Expect::{AfterItem, AfterMember, Colon, End, FirstItem, FirstKey, Key, Value};
    let mut window = Window {
        source: input,
        bytes: vec![0; BLOCK],
        base: 0,
        start: 0,
        end: 0,
        eof: false,
        scanned: 0,
        escaped: false,
    };
    let mut parents = Vec::with_capacity(32);
    let mut state = Value;
    loop {
        let bytes = &window.bytes[window.start..window.end];
        let Some(&byte) = bytes.first() else {
            if !window.eof {
                window.refill()?;
                continue;
            }
            return if matches!(state, End)
                || (jsonc && parents.is_empty() && matches!(state, Value))
            {
                Ok(())
            } else {
                Err(invalid("incomplete JSON input"))
            };
        };
        let offset = window.base + window.start as u64;
        if (byte >= 0x80 || byte == b'/') && bytes.len() < 3 && !window.eof {
            window.refill()?;
            continue;
        }
        if jsonc && matches!(byte, b'{' | b'}' | b'[' | b']' | b',' | b':') {
            sink.punctuation(byte);
        }
        state = match (state, byte) {
            (_, b' ' | b'\t') => {
                if jsonc {
                    sink.space(byte);
                }
                state
            }
            (_, b'\r') if bytes.len() == 1 && !window.eof => {
                window.refill()?;
                continue;
            }
            (_, b'\r') if bytes.get(1) == Some(&b'\n') => state,
            (_, b'\n' | b'\r') => {
                sink.newline(offset).map_err(external)?;
                state
            }
            (_, 0xef) if offset == 0 && bytes.starts_with(b"\xef\xbb\xbf") => {
                // A leading BOM establishes a zero-indent physical line but
                // is transparent to a directive on that same line.
                if jsonc {
                    sink.physical_line("");
                }
                window.start += 3;
                continue;
            }
            (_, 0x0b | 0x0c) if jsonc => {
                sink.space(byte);
                state
            }

            (_, 0x80..) if jsonc => {
                window.start += jsonc_space(bytes)?;
                sink.space(byte);
                continue;
            }
            (_, b'/') if jsonc => {
                let kind = match bytes.get(1) {
                    Some(b'/') => Token::Line,
                    Some(b'*') => Token::Block,
                    _ => return Err(invalid("invalid JSONC comment")),
                };
                let Some(token) = window.token(kind)? else {
                    window.refill()?;
                    continue;
                };
                let span = token.span;
                let (body, mut lines) = token.comment();
                sink.comment(body, span).map_err(external)?;
                lines
                    .try_for_each(|(line, indent)| {
                        sink.newline(line)?;
                        if let Some(prefix) = indent {
                            sink.physical_line(prefix);
                        }
                        Ok::<_, io::Error>(())
                    })
                    .map_err(external)?;
                continue;
            }
            (FirstKey | AfterMember, b'}') | (FirstItem | AfterItem, b']') => {
                sink.close(offset + 1).map_err(external)?;
                parents.pop();
                parents.last().copied().unwrap_or(End)
            }
            (AfterMember, b',') => {
                if jsonc {
                    FirstKey
                } else {
                    Key
                }
            }
            (AfterItem, b',') => {
                if jsonc {
                    FirstItem
                } else {
                    Value
                }
            }
            (Colon, b':') => Value,
            (Value | FirstItem, b'{' | b'[') => {
                let map = byte == b'{';
                sink.open(map, offset).map_err(external)?;
                parents.push(if map { AfterMember } else { AfterItem });
                if map { FirstKey } else { FirstItem }
            }
            (Key | FirstKey, b'"')
            | (Value | FirstItem, b'"' | b'-' | b'0'..=b'9' | b'n' | b'f' | b't') => {
                let kind = if byte == b'"' {
                    Token::Quoted
                } else {
                    Token::Literal
                };
                let Some(token) = window.token(kind)? else {
                    window.refill()?;
                    continue;
                };
                let raw = token.raw;
                if byte == b'"' {
                    let text = if token.escaped {
                        Cow::Owned(
                            serde_json::from_str::<String>(raw)
                                .map_err(|_| invalid("invalid JSON string escape"))?,
                        )
                    } else {
                        Cow::Borrowed(&raw[1..raw.len() - 1])
                    };
                    if matches!(state, Key | FirstKey) {
                        sink.key(&text, raw, token.span).map_err(external)?;
                        state = Colon;
                        continue;
                    }
                    sink.scalar(raw, Some(&text), token.span)
                        .map_err(external)?;
                } else {
                    // IgnoredAny validates decimal syntax without converting to a
                    // bounded machine number. Containers never enter serde.
                    serde_json::from_str::<IgnoredAny>(raw)
                        .map_err(|_| invalid("invalid JSON literal"))?;
                    sink.scalar(raw, None, token.span).map_err(external)?;
                }
                state = parents.last().copied().unwrap_or(End);
                continue;
            }
            _ => return Err(invalid("unexpected JSON token")),
        };
        window.start += 1;
    }
}
