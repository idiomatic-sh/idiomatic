//! The `language` service: free functions named by verb over the domain's types, with no IO and
//! no ports. It says which files are typescript, and in which dialect each is read.

use super::constants::{
    COMMONJS_EXTENSION, DECLARATIONS_END, DECLARATIONS_MARK, EXTENSIONS, JSX_EXTENSION,
    MODULE_EXTENSION, PLAIN_EXTENSION, SCRIPT_COMMONJS_EXTENSION, SCRIPT_EXTENSION,
    SCRIPT_JSX_EXTENSION, SCRIPT_MODULE_EXTENSION,
};
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::syntax::constants::RAISED_FLAG;
use crate::domain::syntax::types::{Dialect, Scripting, Stretch, Written};
use ryo_language::{ByteSlice, Bytes, Flag, NameText, Recognition, SourcePath};

/// Whether `path` names a typescript file: one ending in the language's extension.
#[must_use = "returns whether TypeScript reads this file path"]
pub(crate) fn reads(path: SourcePath<'_>) -> Recognition {
    let raw = <&str>::from(path);
    if EXTENSIONS.iter().any(|extension| raw.ends_with(extension)) {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}

/// The dialect the file at `path` is read in, as TypeScript reads its extension.
#[must_use = "returns the TypeScript or JavaScript dialect for this path"]
pub(crate) fn dialect(path: SourcePath<'_>) -> Dialect {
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
    if name.ends_with(PLAIN_EXTENSION) && name.rfind(DECLARATIONS_MARK).is_some_and(|at| at != 0) {
        Dialect::Declarations
    } else {
        Dialect::TypeScript
    }
}

/// How a file is recognised: the language reads the files it owns, and a file of another format with a block of script.
#[must_use = "returns the recognition verdict"]
pub(crate) fn recognized(own: Recognition, blocks: Option<&[Stretch<'_>]>) -> Recognition {
    if own == Recognition::Reads || blocks.is_some_and(|each| !each.is_empty()) {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}

/// How the file at `path` is read: as it is, or as a script buffer synthesized from embedded blocks.
#[must_use = "returns how the file bytes should be parsed"]
pub(crate) fn reading_of(
    path: SourcePath<'_>,
    bytes: ByteSlice<'_>,
    blocks: Option<&[Stretch<'_>]>,
) -> Scripting {
    let Some(blocks) = blocks.filter(|_| reads(path) == Recognition::Declines) else {
        return Scripting::Own(dialect(path));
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

/// Whether a file is TypeScript, from the text of its `Program`'s syntax flag.
#[must_use = "returns whether the syntax flag is raised"]
pub(crate) fn syntax_flag(flag: NameText<'_>) -> Flag {
    if <&str>::from(flag) == RAISED_FLAG {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}
