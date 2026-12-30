//! Static YAML fixed-name vocabulary and file extension constants.

/// Fixed names registered by the YAML 1.2 provider.
pub(crate) const YAML_FIXED_NAMES: &[&str] = &["true", "false", "null", "~"];

/// Primary YAML file extension matched ASCII case-insensitively.
pub(crate) const YAML_EXTENSION: &str = "yaml";

/// Short YAML file extension matched ASCII case-insensitively.
pub(crate) const YML_EXTENSION: &str = "yml";
