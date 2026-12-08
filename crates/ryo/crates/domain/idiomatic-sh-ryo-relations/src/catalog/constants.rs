//! Catalog spellings shared by multiple declarations.
use super::types::{NameRef, wrap_name_ref};

/// Neutral representation in the checked UTF-8 literal constructor.
pub(super) const EMPTY_NAME: &str = "";

/// Shared catalog spelling `argument-kind`.
pub(crate) const ARGUMENT_KIND: NameRef<'static> = wrap_name_ref("argument-kind");
/// Shared catalog spelling `binding`.
pub(crate) const BINDING: NameRef<'static> = wrap_name_ref("binding");
/// Shared catalog spelling `block`.
pub(crate) const BLOCK: NameRef<'static> = wrap_name_ref("block");
/// Shared catalog spelling `boolean`.
pub(crate) const BOOLEAN: NameRef<'static> = wrap_name_ref("boolean");
/// Shared catalog spelling `carrier`.
pub(crate) const CARRIER: NameRef<'static> = wrap_name_ref("carrier");
/// Shared catalog spelling `child`.
pub(crate) const CHILD: NameRef<'static> = wrap_name_ref("child");
/// Shared catalog spelling `code`.
pub(crate) const CODE: NameRef<'static> = wrap_name_ref("code");
/// Shared catalog spelling `context`.
pub const CONTEXT: NameRef<'static> = wrap_name_ref("context");
/// Shared catalog spelling `conversion`.
pub(crate) const CONVERSION: NameRef<'static> = wrap_name_ref("conversion");
/// Shared catalog spelling `datetime`.
pub(crate) const DATETIME: NameRef<'static> = wrap_name_ref("datetime");
/// Shared catalog spelling `declaration`.
pub(crate) const DECLARATION: NameRef<'static> = wrap_name_ref("declaration");
/// Shared catalog spelling `decoded`.
pub(crate) const DECODED: NameRef<'static> = wrap_name_ref("decoded");
/// Shared catalog spelling `depth`.
pub(crate) const DEPTH: NameRef<'static> = wrap_name_ref("depth");
/// Shared catalog spelling `dialect`.
pub(crate) const DIALECT: NameRef<'static> = wrap_name_ref("dialect");
/// Shared catalog spelling `dynamic-precision`.
pub(crate) const DYNAMIC_PRECISION: NameRef<'static> = wrap_name_ref("dynamic-precision");
/// Shared catalog spelling `dynamic-width`.
pub(crate) const DYNAMIC_WIDTH: NameRef<'static> = wrap_name_ref("dynamic-width");
/// Shared catalog spelling `error-category`.
pub(crate) const ERROR_CATEGORY: NameRef<'static> = wrap_name_ref("error-category");
/// Shared catalog spelling `error-character`.
pub(crate) const ERROR_CHARACTER: NameRef<'static> = wrap_name_ref("error-character");
/// Shared catalog spelling `error-index`.
pub(crate) const ERROR_INDEX: NameRef<'static> = wrap_name_ref("error-index");
/// Shared catalog spelling `field`.
pub(crate) const FIELD: NameRef<'static> = wrap_name_ref("field");
/// Shared catalog spelling `file`.
pub(crate) const FILE: NameRef<'static> = wrap_name_ref("file");
/// Shared catalog spelling `flags`.
pub(crate) const FLAGS: NameRef<'static> = wrap_name_ref("flags");
/// Shared catalog spelling `float`.
pub(crate) const FLOAT: NameRef<'static> = wrap_name_ref("float");
/// Shared catalog spelling `id`.
pub(crate) const ID: NameRef<'static> = wrap_name_ref("id");
/// Shared catalog spelling `integer`.
pub(crate) const INTEGER: NameRef<'static> = wrap_name_ref("integer");
/// Shared catalog spelling `key`.
pub(crate) const KEY: NameRef<'static> = wrap_name_ref("key");
/// Shared catalog spelling `kind`.
pub(crate) const KIND: NameRef<'static> = wrap_name_ref("kind");
/// Shared catalog spelling `lexical`.
pub(crate) const LEXICAL: NameRef<'static> = wrap_name_ref("lexical");
/// Shared catalog spelling `mapping`.
pub(crate) const MAPPING: NameRef<'static> = wrap_name_ref("mapping");
/// Shared catalog spelling `mapping-key`.
pub(crate) const MAPPING_KEY: NameRef<'static> = wrap_name_ref("mapping-key");
/// Shared catalog spelling `mapping-present`.
pub(crate) const MAPPING_PRESENT: NameRef<'static> = wrap_name_ref("mapping-present");
/// Shared catalog spelling `message`.
pub(crate) const MESSAGE: NameRef<'static> = wrap_name_ref("message");
/// Shared catalog spelling `name`.
pub(crate) const NAME: NameRef<'static> = wrap_name_ref("name");
/// Shared catalog spelling `node`.
pub(crate) const NODE: NameRef<'static> = wrap_name_ref("node");
/// Shared catalog spelling `number`.
pub const NUMBER: NameRef<'static> = wrap_name_ref("number");
/// Shared catalog spelling `occurrence`.
pub(crate) const OCCURRENCE: NameRef<'static> = wrap_name_ref("occurrence");
/// Shared catalog spelling `ordinal`.
pub(crate) const ORDINAL: NameRef<'static> = wrap_name_ref("ordinal");
/// Shared catalog spelling `origin`.
pub(crate) const ORIGIN: NameRef<'static> = wrap_name_ref("origin");
/// Shared catalog spelling `outcome`.
pub(crate) const OUTCOME: NameRef<'static> = wrap_name_ref("outcome");
/// Shared catalog spelling `owner`.
pub(crate) const OWNER: NameRef<'static> = wrap_name_ref("owner");
/// Shared catalog spelling `package`.
pub(crate) const PACKAGE: NameRef<'static> = wrap_name_ref("package");
/// Shared catalog spelling `parent`.
pub const PARENT: NameRef<'static> = wrap_name_ref("parent");
/// Shared catalog spelling `parent-ordinal`.
pub(crate) const PARENT_ORDINAL: NameRef<'static> = wrap_name_ref("parent-ordinal");
/// Shared catalog spelling `path`.
pub(crate) const PATH: NameRef<'static> = wrap_name_ref("path");
/// Shared catalog spelling `phase`.
pub(crate) const PHASE: NameRef<'static> = wrap_name_ref("phase");
/// Shared catalog spelling `positional-consumption`.
pub(crate) const POSITIONAL_CONSUMPTION: NameRef<'static> = wrap_name_ref("positional-consumption");
/// Shared catalog spelling `precision-mode`.
pub(crate) const PRECISION_MODE: NameRef<'static> = wrap_name_ref("precision-mode");
/// Shared catalog spelling `radix`.
pub(crate) const RADIX: NameRef<'static> = wrap_name_ref("radix");
/// Shared catalog spelling `reference`.
pub(crate) const REFERENCE: NameRef<'static> = wrap_name_ref("reference");
/// Shared catalog spelling `refinement`.
pub(crate) const REFINEMENT: NameRef<'static> = wrap_name_ref("refinement");
/// Shared catalog spelling `representation`.
pub(crate) const REPRESENTATION: NameRef<'static> = wrap_name_ref("representation");
/// Shared catalog spelling `root`.
pub(crate) const ROOT: NameRef<'static> = wrap_name_ref("root");
/// Shared catalog spelling `scope`.
pub(crate) const SCOPE: NameRef<'static> = wrap_name_ref("scope");
/// Shared catalog spelling `segment`.
pub(crate) const SEGMENT: NameRef<'static> = wrap_name_ref("segment");
/// Shared catalog spelling `segment-ordinal`.
pub(crate) const SEGMENT_ORDINAL: NameRef<'static> = wrap_name_ref("segment-ordinal");
/// Shared catalog spelling `since-major`.
pub(crate) const SINCE_MAJOR: NameRef<'static> = wrap_name_ref("since-major");
/// Shared catalog spelling `since-minor`.
pub(crate) const SINCE_MINOR: NameRef<'static> = wrap_name_ref("since-minor");
/// Shared catalog spelling `source`.
pub const SOURCE: NameRef<'static> = wrap_name_ref("source");
/// Shared catalog spelling `span`.
pub(crate) const SPAN: NameRef<'static> = wrap_name_ref("span");
/// Shared catalog spelling `target`.
pub(crate) const TARGET: NameRef<'static> = wrap_name_ref("target");
/// Shared catalog spelling `text`.
pub(crate) const TEXT: NameRef<'static> = wrap_name_ref("text");
/// Shared catalog spelling `the file could not be parsed`.
pub const UNPARSED: NameRef<'static> = wrap_name_ref("the file could not be parsed");
/// Shared catalog spelling `the file has syntax errors`.
pub const SYNTAX_ERRORS: NameRef<'static> = wrap_name_ref("the file has syntax errors");
/// Shared catalog spelling `value`.
pub(crate) const VALUE: NameRef<'static> = wrap_name_ref("value");
/// Shared catalog spelling `width-mode`.
pub(crate) const WIDTH_MODE: NameRef<'static> = wrap_name_ref("width-mode");
