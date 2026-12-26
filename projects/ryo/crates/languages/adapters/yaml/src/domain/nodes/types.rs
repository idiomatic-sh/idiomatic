//! Closed set of YAML 1.2 AST production kinds from `tree-sitter-yaml`.

/// Concrete YAML AST production kinds serialized in kebab-case.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Node {
    /// Root YAML stream containing zero or more documents (`stream`).
    Stream,
    /// Single YAML document (`document`).
    Document,
    /// Block-style node wrapper carrying optional anchor/tag (`block_node`).
    #[strum(serialize = "block-node")]
    BlockValue,
    /// Flow-style node wrapper carrying optional anchor/tag (`flow_node`).
    #[strum(serialize = "flow-node")]
    FlowValue,
    /// Block mapping (`block_mapping`).
    BlockMapping,
    /// Block mapping entry with `key` and `value` fields (`block_mapping_pair`).
    BlockMappingPair,
    /// Block sequence (`block_sequence`).
    BlockSequence,
    /// Block sequence entry (`block_sequence_item`).
    BlockSequenceItem,
    /// Literal (`|`) or folded (`>`) block scalar (`block_scalar`).
    BlockScalar,
    /// Flow mapping `{ ... }` (`flow_mapping`).
    FlowMapping,
    /// Flow mapping entry with `key` and `value` fields (`flow_pair`).
    FlowPair,
    /// Flow sequence `[ ... ]` (`flow_sequence`).
    FlowSequence,
    /// Unquoted plain scalar wrapper (`plain_scalar`).
    PlainScalar,
    /// Single-quoted scalar `'...'` (`single_quote_scalar`).
    SingleQuoteScalar,
    /// Double-quoted scalar `"..."` (`double_quote_scalar`).
    DoubleQuoteScalar,
    /// Boolean plain scalar (`boolean_scalar`).
    BooleanScalar,
    /// Floating-point plain scalar (`float_scalar`).
    FloatScalar,
    /// Integer plain scalar (`integer_scalar`).
    IntegerScalar,
    /// Null plain scalar (`null_scalar`).
    NullScalar,
    /// String plain scalar (`string_scalar`).
    StringScalar,
    /// Timestamp plain scalar (`timestamp_scalar`).
    TimestampScalar,
    /// Escape sequence inside a quoted scalar (`escape_sequence`).
    EscapeSequence,
    /// Alias reference `*name` (`alias`).
    Alias,
    /// Alias identifier (`alias_name`).
    AliasName,
    /// Anchor definition `&name` (`anchor`).
    Anchor,
    /// Anchor identifier (`anchor_name`).
    AnchorName,
    /// Explicit YAML tag `!tag` (`tag`).
    Tag,
    /// `%YAML` directive (`yaml_directive`).
    YamlDirective,
    /// Version argument of `%YAML` (`yaml_version`).
    YamlVersion,
    /// `%TAG` directive (`tag_directive`).
    TagDirective,
    /// Handle argument of `%TAG` (`tag_handle`).
    TagHandle,
    /// Prefix argument of `%TAG` (`tag_prefix`).
    TagPrefix,
    /// Reserved directive (`reserved_directive`).
    ReservedDirective,
    /// Reserved directive name (`directive_name`).
    DirectiveName,
    /// Reserved directive parameter (`directive_parameter`).
    DirectiveParameter,
}
