//! Pure streaming XML lexer and entity decoder for `JUnit` reports.

use super::super::constants::{
    ERR_BAD_ENTITY, ERR_MALFORMED_ATTR, ERR_MALFORMED_TAG, ERR_UNCLOSED_CDATA,
    ERR_UNCLOSED_COMMENT, ERR_UNCLOSED_DOCTYPE, ERR_UNCLOSED_PI,
};

/// One XML event yielded by [`CursorSchema`].
pub(in super::super) enum EventSchema<'a> {
    /// Opening tag `<name attrs...>` (with `self_closing = true` for `<name .../>`).
    Open {
        /// Tag name.
        name: &'a str,
        /// Unescaped attribute name/value pairs.
        attrs: Vec<(String, String)>,
        /// Whether the tag ended with `/>`.
        self_closing: bool,
    },
    /// Closing tag `</name>`.
    Close(&'a str),
    /// Character data outside CDATA (raw, not yet entity-decoded).
    Text(&'a str),
    /// Verbatim `<![CDATA[...]]>` text.
    Cdata(&'a str),
    /// A `<!DOCTYPE ...>` declaration (validated in prolog only).
    Doctype,
}

/// Raw XML text awaiting entity unescaping.
struct RawTextSchema<'a>(&'a str);

impl TryFrom<RawTextSchema<'_>> for String {
    type Error = String;

    fn try_from(raw: RawTextSchema<'_>) -> Result<Self, Self::Error> {
        unescape(raw.0)
    }
}

/// A cursor over the remaining slice of XML text.
pub(in super::super) struct CursorSchema<'a> {
    /// Unconsumed suffix of the input.
    rest: &'a str,
}

/// Decodes one XML entity name or numeric character reference (without `&` and `;`).
fn decode_entity(entity: &str) -> Result<char, String> {
    match entity {
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "amp" => Ok('&'),
        "quot" => Ok('"'),
        "apos" => Ok('\''),
        other => {
            let digits = other
                .strip_prefix('#')
                .ok_or_else(|| ERR_BAD_ENTITY.to_owned())?;
            let parsed = if let Some(hex) = digits
                .strip_prefix('x')
                .or_else(|| digits.strip_prefix('X'))
            {
                u32::from_str_radix(hex, 16_u32)
            } else {
                digits.parse::<u32>()
            };
            let Ok(code) = parsed else {
                return Err(ERR_BAD_ENTITY.to_owned());
            };
            if code == 0_u32 {
                return Err(ERR_BAD_ENTITY.to_owned());
            }
            char::from_u32(code).ok_or_else(|| ERR_BAD_ENTITY.to_owned())
        }
    }
}

/// Unescapes standard XML entities and numeric character references in a single pass.
pub(in super::super) fn unescape(raw: &str) -> Result<String, String> {
    if !raw.contains('&') {
        return Ok(raw.to_owned());
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((before, after_amp)) = rest.split_once('&') {
        out.push_str(before);
        let Some((entity, tail)) = after_amp.split_once(';') else {
            return Err(ERR_BAD_ENTITY.to_owned());
        };
        out.push(decode_entity(entity)?);
        rest = tail;
    }
    out.push_str(rest);
    Ok(out)
}

impl<'a> CursorSchema<'a> {
    /// Creates a cursor over `text`, stripping an optional UTF-8 BOM.
    pub(in super::super) fn of(text: &'a str) -> Self {
        Self {
            rest: text.strip_prefix('\u{FEFF}').unwrap_or(text),
        }
    }

    /// Skips XML whitespace.
    fn skip_ws(&mut self) {
        self.rest = self.rest.trim_start_matches(char::is_whitespace);
    }

    /// Consumes a valid XML name.
    fn take_name(&mut self) -> Result<&'a str, String> {
        let mut chars = self.rest.char_indices();
        let Some((_, first)) = chars.next() else {
            return Err(ERR_MALFORMED_TAG.to_owned());
        };
        if !(first.is_ascii_alphabetic() || matches!(first, '_' | ':')) {
            return Err(ERR_MALFORMED_TAG.to_owned());
        }
        let end = chars
            .find(|&(_, ch)| !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':')))
            .map_or(self.rest.len(), |(idx, _)| idx);
        let name = self
            .rest
            .get(..end)
            .ok_or_else(|| ERR_MALFORMED_TAG.to_owned())?;
        self.rest = self
            .rest
            .get(end..)
            .ok_or_else(|| ERR_MALFORMED_TAG.to_owned())?;
        Ok(name)
    }

    /// Skips a `prefix ... suffix` delimited construct, returning `err` if unterminated.
    fn skip_delimited(&mut self, prefix: &str, suffix: &str, err: &str) -> Result<&'a str, String> {
        let after = self
            .rest
            .strip_prefix(prefix)
            .ok_or_else(|| err.to_owned())?;
        let (body, tail) = after.split_once(suffix).ok_or_else(|| err.to_owned())?;
        self.rest = tail;
        Ok(body)
    }

    /// Skips a `<!DOCTYPE ...>` declaration, respecting quotes and internal `[...]` subset.
    fn skip_doctype(&mut self) -> Result<(), String> {
        let after = self
            .rest
            .strip_prefix("<!DOCTYPE")
            .ok_or_else(|| ERR_UNCLOSED_DOCTYPE.to_owned())?;
        let (mut quote, mut brackets) = (None, 0_usize);
        for (idx, ch) in after.char_indices() {
            if quote == Some(ch) {
                quote = None;
            } else if quote.is_some() {
                // Inside quoted string.
            } else if ch == '"' || ch == '\'' {
                quote = Some(ch);
            } else if ch == '[' {
                brackets += 1_usize;
            } else if ch == ']' {
                brackets = brackets.saturating_sub(1_usize);
            } else if ch == '>' && brackets == 0_usize {
                self.rest = after
                    .get(idx + 1_usize..)
                    .ok_or_else(|| ERR_UNCLOSED_DOCTYPE.to_owned())?;
                return Ok(());
            } else {
                // Inside DOCTYPE content.
            }
        }
        Err(ERR_UNCLOSED_DOCTYPE.to_owned())
    }

    /// Parses one quoted attribute value and unescapes its XML entities.
    fn take_attr_value(&mut self) -> Result<String, String> {
        let Some(quote) = self
            .rest
            .chars()
            .next()
            .filter(|ch| matches!(ch, '"' | '\''))
        else {
            return Err(ERR_MALFORMED_ATTR.to_owned());
        };
        let after = self
            .rest
            .get(1_usize..)
            .ok_or_else(|| ERR_MALFORMED_ATTR.to_owned())?;
        let (raw, tail) = after
            .split_once(quote)
            .ok_or_else(|| ERR_MALFORMED_ATTR.to_owned())?;
        if raw.contains('<') {
            return Err(ERR_MALFORMED_ATTR.to_owned());
        }
        self.rest = tail;
        String::try_from(RawTextSchema(raw))
    }

    /// Parses the attributes and closing delimiter (`>` or `/>`) of an opening tag.
    fn take_attributes(&mut self) -> Result<(Vec<(String, String)>, bool), String> {
        let mut attrs = Vec::new();
        loop {
            let had_ws = self.rest.starts_with(char::is_whitespace);
            self.skip_ws();
            if let Some(tail) = self.rest.strip_prefix("/>") {
                self.rest = tail;
                return Ok((attrs, true));
            }
            if let Some(tail) = self.rest.strip_prefix('>') {
                self.rest = tail;
                return Ok((attrs, false));
            }
            if !had_ws {
                return Err(ERR_MALFORMED_ATTR.to_owned());
            }
            let name = self.take_name()?.to_owned();
            if attrs.iter().any(|(existing, _)| existing == &name) {
                return Err(ERR_MALFORMED_ATTR.to_owned());
            }
            self.skip_ws();
            self.rest = self
                .rest
                .strip_prefix('=')
                .ok_or_else(|| ERR_MALFORMED_ATTR.to_owned())?;
            self.skip_ws();
            let value = self.take_attr_value()?;
            attrs.push((name, value));
        }
    }

    /// Advances to the next significant XML event, skipping comments and processing instructions.
    pub(in super::super) fn next_event(&mut self) -> Result<Option<EventSchema<'a>>, String> {
        while !self.rest.is_empty() {
            if !self.rest.starts_with('<') {
                let (chunk, tail) = self.rest.find('<').map_or((self.rest, ""), |pos| {
                    (
                        self.rest.get(..pos).unwrap_or_default(),
                        self.rest.get(pos..).unwrap_or_default(),
                    )
                });
                self.rest = tail;
                return Ok(Some(EventSchema::Text(chunk)));
            }
            if self.rest.starts_with("<!--") {
                let _: &str = self.skip_delimited("<!--", "-->", ERR_UNCLOSED_COMMENT)?;
            } else if self.rest.starts_with("<?") {
                let _: &str = self.skip_delimited("<?", "?>", ERR_UNCLOSED_PI)?;
            } else if self.rest.starts_with("<![CDATA[") {
                let body = self.skip_delimited("<![CDATA[", "]]>", ERR_UNCLOSED_CDATA)?;
                return Ok(Some(EventSchema::Cdata(body)));
            } else if self.rest.starts_with("<!DOCTYPE") {
                self.skip_doctype()?;
                return Ok(Some(EventSchema::Doctype));
            } else if let Some(after_close) = self.rest.strip_prefix("</") {
                self.rest = after_close;
                let name = self.take_name()?;
                self.skip_ws();
                self.rest = self
                    .rest
                    .strip_prefix('>')
                    .ok_or_else(|| ERR_MALFORMED_TAG.to_owned())?;
                return Ok(Some(EventSchema::Close(name)));
            } else {
                self.rest = self
                    .rest
                    .get(1_usize..)
                    .ok_or_else(|| ERR_MALFORMED_TAG.to_owned())?;
                let name = self.take_name()?;
                let (attrs, self_closing) = self.take_attributes()?;
                return Ok(Some(EventSchema::Open {
                    name,
                    attrs,
                    self_closing,
                }));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
