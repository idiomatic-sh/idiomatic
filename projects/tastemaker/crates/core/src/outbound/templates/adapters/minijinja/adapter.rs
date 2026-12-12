//! The templates port, implemented with minijinja: strict about names the context does not hold, trailing newlines
//! kept, and the case filters of heck.

use heck::{
    ToKebabCase as _, ToLowerCamelCase as _, ToShoutySnakeCase as _, ToSnakeCase as _,
    ToUpperCamelCase as _,
};

use super::constants::{
    CAMEL, KEBAB, KEBAB_TEXT, MAX_RENDERED_BYTES, OUTPUT_TOO_LARGE, PASCAL, REFUSE, SHOUTY, SNAKE,
    TEMPLATE_FUEL_LIMIT,
};
use super::types::{ByteLimit, OutputStatus, RenderedBuffer};
use crate::outbound::templates::errors::TemplatesError;
use crate::outbound::templates::interface::TemplatesPort;
use tastemaker_values::domain::contexts::constants::{
    CAPTURES, IDENTIFIER_JOIN, INSTANCES, KEBAB_JOIN, PRESENT,
};
use tastemaker_values::domain::contexts::types::{ContextKey, ContextKeys, Present, RenderContext};
use tastemaker_values::domain::definitions::types::TemplateText;
use tastemaker_values::domain::files::types::FileText;

/// The minijinja templates adapter.
#[derive(Debug)]
pub(crate) struct TemplatesMinijinjaAdapter {
    /// The environment, configured once: strict names, kept trailing newlines, the case filters and `refuse`.
    environment: minijinja::Environment<'static>,
}

impl TemplatesMinijinjaAdapter {
    /// The adapter, its environment configured once.
    #[must_use]
    pub(crate) fn new() -> Self {
        let mut environment = minijinja::Environment::new();
        environment.set_undefined_behavior(minijinja::UndefinedBehavior::Strict);
        environment.set_keep_trailing_newline(true);
        environment.set_fuel(Some(TEMPLATE_FUEL_LIMIT));
        environment.add_filter(PASCAL, |value: &str| value.to_upper_camel_case());
        environment.add_filter(CAMEL, |value: &str| value.to_lower_camel_case());
        environment.add_filter(SNAKE, |value: &str| value.to_snake_case());
        environment.add_filter(KEBAB, |value: &str| value.to_kebab_case());
        environment.add_filter(SHOUTY, |value: &str| value.to_shouty_snake_case());
        environment.add_function(
            REFUSE,
            |why: minijinja::Value| -> Result<minijinja::Value, minijinja::Error> {
                Err(minijinja::Error::new(
                    minijinja::ErrorKind::InvalidOperation,
                    why.to_string(),
                ))
            },
        );
        Self { environment }
    }

    /// The names `parsed` reads that neither `given` nor the environment's globals hold, in order.
    fn unset(
        &self,
        parsed: &minijinja::Template<'_, '_>,
        given: &minijinja::Value,
    ) -> Vec<ContextKey> {
        parsed
            .undeclared_variables(true)
            .into_iter()
            .filter_map(|name| {
                let mut segments = name.split('.');
                let first = segments.next()?;
                let mut current = match given.get_attr(first) {
                    Ok(value) if !value.is_undefined() => value,
                    Ok(_) => {
                        if let Some((_, global)) = self
                            .environment
                            .globals()
                            .find(|(global, _)| *global == first)
                        {
                            global
                        } else {
                            return Some(ContextKey(
                                first.replace(IDENTIFIER_JOIN, KEBAB_TEXT).into(),
                            ));
                        }
                    }
                    Err(_) => {
                        return Some(ContextKey(
                            first.replace(IDENTIFIER_JOIN, KEBAB_TEXT).into(),
                        ));
                    }
                };
                let mut end = first.len();
                for segment in segments {
                    end += 1 + segment.len();
                    match current.get_attr(segment) {
                        Ok(value) if !value.is_undefined() => current = value,
                        Ok(_) | Err(_) => {
                            // Said as it is written, `item-trait`, never as the identifier the template reads it by.
                            return name.get(..end).map(|missing| {
                                ContextKey(missing.replace(IDENTIFIER_JOIN, KEBAB_TEXT).into())
                            });
                        }
                    }
                }
                None
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}

/// Sink that caps rendered template output at `limit` bytes before failing the write.
struct BoundedWriter {
    /// Bytes written so far.
    buffer: RenderedBuffer,
    /// Maximum allowed output bytes.
    limit: ByteLimit,
    /// Tracks whether a write attempted to exceed `limit`.
    status: OutputStatus,
}

impl std::io::Write for BoundedWriter {
    fn write(&mut self, chunk: &[u8]) -> std::io::Result<usize> {
        if self.buffer.0.len().saturating_add(chunk.len()) > self.limit.0 {
            self.status = OutputStatus::Exceeded;
            return Err(std::io::Error::other(OUTPUT_TOO_LARGE));
        }
        self.buffer.0.extend_from_slice(chunk);
        Ok(chunk.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What the content reads: its values, and the three maps under their reserved names. A param is kebab-case and a
/// template's variable an identifier, so `item-trait` is read as `item_trait`.
fn values(context: &RenderContext) -> minijinja::Value {
    let mut values = context
        .values
        .iter()
        .map(|(name, value)| {
            (
                name.0.replace(KEBAB_JOIN, IDENTIFIER_JOIN),
                minijinja::Value::from(&*value.0),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let captured = context
        .captured
        .iter()
        .map(|(name, found)| {
            (
                name.0.to_string(),
                found
                    .iter()
                    .map(|value| value.0.to_string())
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    let present = context
        .present
        .iter()
        .map(|(name, present)| (name.0.to_string(), *present == Present::Yes))
        .collect::<std::collections::BTreeMap<_, _>>();
    let instances = context
        .instances
        .iter()
        .map(|(name, found)| {
            (
                name.0.to_string(),
                found
                    .iter()
                    .map(|instance| {
                        instance
                            .0
                            .iter()
                            .map(|(key, value)| (key.0.to_string(), value.0.to_string()))
                            .collect::<std::collections::BTreeMap<_, _>>()
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    values.extend([
        (
            CAPTURES.to_owned(),
            minijinja::Value::from_serialize(captured),
        ),
        (
            PRESENT.to_owned(),
            minijinja::Value::from_serialize(present),
        ),
        (
            INSTANCES.to_owned(),
            minijinja::Value::from_serialize(instances),
        ),
    ]);
    minijinja::Value::from_serialize(values)
}

impl TemplatesPort for TemplatesMinijinjaAdapter {
    fn render(
        &self,
        template: &TemplateText,
        context: &RenderContext,
    ) -> Result<FileText, TemplatesError> {
        let parsed = self
            .environment
            .template_from_str(&template.0)
            .map_err(|error| TemplatesError::Render {
                reason: error.to_string(),
            })?;
        let given = values(context);
        let mut writer = BoundedWriter {
            buffer: RenderedBuffer::default(),
            limit: ByteLimit(MAX_RENDERED_BYTES),
            status: OutputStatus::Within,
        };
        match parsed.render_to_write(&given, &mut writer) {
            Ok(_) => String::from_utf8(writer.buffer.0)
                .map(|text| FileText(text.into()))
                .map_err(|error| TemplatesError::Render {
                    reason: error.to_string(),
                }),
            Err(error) => {
                if writer.status == OutputStatus::Exceeded {
                    return Err(TemplatesError::Render {
                        reason: OUTPUT_TOO_LARGE.to_owned(),
                    });
                }
                let unset = self.unset(&parsed, &given);
                if error.kind() == minijinja::ErrorKind::UndefinedError && !unset.is_empty() {
                    Err(TemplatesError::Unset {
                        reason: error.to_string(),
                        names: unset.iter().fold(String::new(), |names, name| {
                            if names.is_empty() {
                                format!("`{}`", name.0)
                            } else {
                                format!("{names}, `{}`", name.0)
                            }
                        }),
                    })
                } else {
                    Err(TemplatesError::Render {
                        reason: error.to_string(),
                    })
                }
            }
        }
    }

    fn reads(&self, template: &TemplateText) -> Result<ContextKeys, TemplatesError> {
        let compiled = self
            .environment
            .template_from_str(&template.0)
            .map_err(|error| TemplatesError::Render {
                reason: error.to_string(),
            })?;
        Ok(ContextKeys(
            compiled
                .undeclared_variables(true)
                .iter()
                .flat_map(|name| {
                    name.split('.')
                        .map(|part| ContextKey(part.replace(IDENTIFIER_JOIN, KEBAB_TEXT).into()))
                        .collect::<Vec<_>>()
                })
                .collect(),
        ))
    }
}
