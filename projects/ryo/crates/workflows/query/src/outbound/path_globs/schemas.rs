//! Checked conversion from caller-supplied [`GlobSchema`] text into validated [`Glob`] values.

use super::errors::PathGlobsError;
use super::types::{Glob, GlobRefusal, GlobSchema};
use globset::GlobBuilder;

impl TryFrom<GlobSchema> for Glob {
    type Error = PathGlobsError;

    fn try_from(schema: GlobSchema) -> Result<Self, Self::Error> {
        drop(
            GlobBuilder::new(schema.as_ref())
                .literal_separator(true)
                .build()
                .map_err(|error| PathGlobsError::BadGlob {
                    glob: schema.clone(),
                    reason: GlobRefusal::from(error.to_string()),
                })?,
        );
        Ok(Self(schema.0))
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
