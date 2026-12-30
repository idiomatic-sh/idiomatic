//! Stage-1 inline byte-regex compilation executed once at pack compile time.

use super::super::super::super::errors::CompareCompileError;
use super::super::super::ir::schema::CompareTextSlice;
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, FullRegexData};
use crate::direct_match::concepts::vm_search::schema::CompiledByteRegex;
use regex::bytes::Regex as BytesRegex;
use ryo_language::Flag;

/// Compile one Stage-1 inline extract byte regex pattern at pack compile time.
pub(super) fn compile_extract_regex(
    pattern: CompareTextSlice<'_>,
) -> Result<CompiledRegex, CompareCompileError> {
    let compiled = match BytesRegex::new(pattern.0) {
        Ok(regex) => CompiledByteRegex(regex),
        Err(_) => return Err(CompareCompileError::InvalidRegex),
    };
    Ok(CompiledRegex::Full(Box::new(FullRegexData {
        regex: compiled,
        min_len: 0_usize,
        has_first_byte: Flag::Lowered,
        first_byte: [0_u64; 2],
    })))
}
