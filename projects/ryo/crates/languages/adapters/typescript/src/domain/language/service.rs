//! Native path recognition and file classification.

use super::constants::{
    COMMONJS_EXTENSION, DECLARATIONS_END, DECLARATIONS_MARK, EXTENSIONS, JSX_EXTENSION,
    MODULE_EXTENSION, PLAIN_EXTENSION, SCRIPT_COMMONJS_EXTENSION, SCRIPT_EXTENSION,
    SCRIPT_JSX_EXTENSION, SCRIPT_MODULE_EXTENSION,
};
use super::interface::Language;
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::syntax::types::{Dialect, Scripting, Stretch, Written};
use ryo_language::{ByteSlice, Bytes, Recognition, SourcePath};

/// Whether `path` names a typescript file: one ending in the language's extension.
#[must_use = "returns whether TypeScript reads this file path"]
fn reads(path: SourcePath<'_>) -> Recognition {
    let raw = <&str>::from(path);
    if EXTENSIONS.iter().any(|extension| raw.ends_with(extension)) {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}

/// Native file classification measured by the kit bound when linking the provider.
#[derive(Debug)]
pub(crate) struct LanguageService<I> {
    /// The provider's measuring kit.
    instruments: I,
}

impl<I: ryo_language::Instruments> LanguageService<I> {
    /// Binds the kit once for all path queries.
    #[must_use = "returns the language service"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Language for LanguageService<I> {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LanguageService.recognizes)
            )));
        let answer = reads(path);
        self.instruments.leave(start, &[]);
        answer
    }

    fn dialect(&self, path: SourcePath<'_>) -> Dialect {
        let raw = <&str>::from(path);
        let name = raw.rsplit(SEPARATOR).next().unwrap_or(raw);
        if name.ends_with(SCRIPT_MODULE_EXTENSION) {
            return Dialect::JavaScriptModule;
        }
        if name.ends_with(SCRIPT_COMMONJS_EXTENSION) {
            return Dialect::JavaScriptCommonJs;
        }
        if name.ends_with(SCRIPT_JSX_EXTENSION) {
            return Dialect::Jsx;
        }
        if name.ends_with(SCRIPT_EXTENSION) {
            return Dialect::JavaScript;
        }
        if name.ends_with(JSX_EXTENSION) {
            return Dialect::Tsx;
        }
        let marked_before = |extension| {
            name.strip_suffix(extension).is_some_and(|base| {
                base.len() > DECLARATIONS_END.len() && base.ends_with(DECLARATIONS_END)
            })
        };
        if name.ends_with(MODULE_EXTENSION) {
            return if marked_before(MODULE_EXTENSION) {
                Dialect::ModuleDeclarations
            } else {
                Dialect::Module
            };
        }
        if name.ends_with(COMMONJS_EXTENSION) {
            return if marked_before(COMMONJS_EXTENSION) {
                Dialect::CommonJsDeclarations
            } else {
                Dialect::CommonJs
            };
        }
        if name.ends_with(PLAIN_EXTENSION)
            && name.rfind(DECLARATIONS_MARK).is_some_and(|at| at != 0)
        {
            Dialect::Declarations
        } else {
            Dialect::TypeScript
        }
    }

    fn recognized(&self, path: SourcePath<'_>, blocks: Option<&[Stretch<'_>]>) -> Recognition {
        if reads(path) == Recognition::Reads || blocks.is_some_and(|each| !each.is_empty()) {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    fn reading_of(
        &self,
        path: SourcePath<'_>,
        bytes: ByteSlice<'_>,
        blocks: Option<&[Stretch<'_>]>,
    ) -> Scripting {
        let Some(blocks) = blocks.filter(|_| reads(path) == Recognition::Declines) else {
            return Scripting::Own(self.dialect(path));
        };
        let mut script: Vec<u8> = <&[u8]>::from(bytes)
            .iter()
            .map(|byte| {
                if matches!(byte, b'\n' | b'\r') {
                    *byte
                } else {
                    b' '
                }
            })
            .collect();
        for block in blocks {
            let start = usize::from(block.start);
            let slice = <&[u8]>::from(block.text);
            if let Some(place) = script.get_mut(start..start + slice.len()) {
                place.copy_from_slice(slice);
            }
        }
        let read_as = if blocks.iter().any(|block| block.written == Written::Tsx) {
            Dialect::Tsx
        } else if blocks
            .iter()
            .any(|block| block.written == Written::TypeScript)
        {
            Dialect::TypeScript
        } else {
            Dialect::JavaScript
        };
        Scripting::Script(Bytes::from(script), read_as)
    }
}
