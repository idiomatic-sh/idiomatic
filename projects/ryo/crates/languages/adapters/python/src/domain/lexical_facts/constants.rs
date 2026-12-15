//! The implicit-name catalogs and names of the `lexical_facts` concept.
use super::types::CatalogName;
use ryo_language::{Integer, NameText};

/// The text `builtin`.
pub(crate) const BUILTIN: &str = crate::domain::syntax::constants::BUILTIN;
/// The text `module-global`.
pub(crate) const MODULE_GLOBAL: &str = "module-global";
/// The text `WindowsError`.
pub(crate) const WINDOWSERROR: &str = "WindowsError";
/// The text `platform-builtin`.
pub(crate) const PLATFORM_BUILTIN: &str = "platform-builtin";
/// The text `__annotations__`.
pub(crate) const ANNOTATIONS: NameText<'static> = NameText("__annotations__");
/// The text `__builtins__`.
pub(crate) const BUILTINS: NameText<'static> = NameText("__builtins__");
/// The text `__cached__`.
pub(crate) const CACHED: NameText<'static> = NameText("__cached__");
/// The text `__doc__`.
pub(crate) const DOC: NameText<'static> = NameText("__doc__");
/// The text `__file__`.
pub(crate) const FILE: NameText<'static> = NameText("__file__");
/// The text `__loader__`.
pub(crate) const LOADER: NameText<'static> = NameText("__loader__");
/// The text `__name__`.
pub(crate) const NAME: NameText<'static> = NameText("__name__");
/// The text `__package__`.
pub(crate) const PACKAGE: NameText<'static> = NameText("__package__");
/// The text `__spec__`.
pub(crate) const SPEC: NameText<'static> = NameText("__spec__");
/// The text `__warningregistry__`.
pub(crate) const WARNINGREGISTRY: NameText<'static> = NameText("__warningregistry__");
/// The text `__annotate__`.
pub(crate) const ANNOTATE: NameText<'static> = NameText("__annotate__");
/// The kinds of an implicit name and the one name of a platform, as a filler writes them: the same in every file, so fixed names
/// of the run. The names of the catalogs are fixed names too, read from the catalogs.
pub(crate) const FIXED_NAMES: &[NameText<'static>] = &[
    NameText(BUILTIN),
    NameText(MODULE_GLOBAL),
    NameText(WINDOWSERROR),
    NameText(PLATFORM_BUILTIN),
];

/// Build a static catalog row from a name and its first supported version.
const fn catalog(name: NameText<'static>, major: Integer, minor: Integer) -> CatalogName {
    CatalogName { name, major, minor }
}

/// Names supplied by the builtins environment, including attributes of the builtins module.
pub(crate) const BUILTIN_ATTRIBUTES: &[CatalogName] = &[
    catalog(
        DOC,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        LOADER,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        NAME,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        PACKAGE,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        SPEC,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((4_i64).to_le_bytes()),
    ),
];

/// Selected known names installed by Python's module environment, not declarations.
pub(crate) const MODULE_GLOBALS: &[CatalogName] = &[
    catalog(
        ANNOTATIONS,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((6_i64).to_le_bytes()),
    ),
    catalog(
        BUILTINS,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        CACHED,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((2_i64).to_le_bytes()),
    ),
    catalog(
        DOC,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        FILE,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        LOADER,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        NAME,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        PACKAGE,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        SPEC,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((4_i64).to_le_bytes()),
    ),
    catalog(
        WARNINGREGISTRY,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((0_i64).to_le_bytes()),
    ),
    catalog(
        ANNOTATE,
        ryo_language::integer_from_le_bytes((3_i64).to_le_bytes()),
        ryo_language::integer_from_le_bytes((14_i64).to_le_bytes()),
    ),
];
