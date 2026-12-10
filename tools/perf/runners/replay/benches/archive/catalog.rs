//! Reproduce only the derived metadata, tree-edge and symbol payloads of the Django catalog capture.
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Read as _};
use std::path::Path;

/// Authenticate an existing capture before deriving any new evidence.
fn checked(path: &Path, expected: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    let bytes = fs::read(path)?;
    if format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err(format!("{}: unexpected input digest", path.display()).into());
    }
    Ok(bytes)
}

/// Read one little-endian u32 from the retained stream.
fn number(source: &mut &[u8]) -> io::Result<u32> {
    let mut word = [0; 4];
    source.read_exact(&mut word)?;
    Ok(u32::from_le_bytes(word))
}

/// Skip the original length-prefixed spelling without copying it.
fn skip_spelling(source: &mut &[u8]) -> Result<(), Box<dyn Error>> {
    let length = usize::try_from(number(source)?)?;
    *source = source.get(length..).ok_or("truncated spelling")?;
    Ok(())
}

/// Project the first 1,024 actual lookups while validating the complete original stream.
fn symbol_rows(bytes: &[u8]) -> Result<String, Box<dyn Error>> {
    let mut source = bytes
        .strip_prefix(b"RYS1")
        .ok_or("invalid symbol capture")?;
    let base = number(&mut source)?;
    let own = number(&mut source)?;
    let calls = number(&mut source)?;
    let _initial_base_id = number(&mut source)?;
    let _initial_own_id = number(&mut source)?;
    for _ in 0..base + own {
        skip_spelling(&mut source)?;
    }
    let mut rows = String::new();
    for index in 0..calls {
        let symbol = number(&mut source)?;
        skip_spelling(&mut source)?;
        if index < 1024 {
            writeln!(rows, "{symbol}")?;
        }
    }
    if !source.is_empty() || calls < 1024 {
        return Err("incomplete symbol trace".into());
    }
    Ok(rows)
}

/// Project parent-child rows from the original ordered structural tree.
fn tree_rows(bytes: &[u8]) -> Result<String, Box<dyn Error>> {
    let data = bytes
        .strip_prefix(b"RYOTREE1")
        .ok_or("invalid tree capture")?;
    let tree: serde_json::Value = serde_json::from_slice(data)?;
    let elements = tree
        .get("elements")
        .and_then(serde_json::Value::as_array)
        .ok_or("missing tree elements")?;
    let mut rows = String::new();
    let mut count = 0_usize;
    for (parent, element) in elements.iter().enumerate() {
        for child in element
            .get(9)
            .and_then(serde_json::Value::as_array)
            .ok_or("missing ordered children")?
        {
            let child = usize::try_from(child.as_u64().ok_or("missing child number")?)?;
            let row = elements.get(child).ok_or("invalid child number")?;
            writeln!(
                rows,
                "{parent}\t{child}\t{}\t{}\t{}\t{}",
                row.get(3).ok_or("missing ordinal")?,
                row.get(1).ok_or("missing kind")?,
                row.get(4).ok_or("missing start")?,
                row.get(5).ok_or("missing end")?
            )?;
            count += 1;
            if count == 1024 {
                return Ok(rows);
            }
        }
    }
    Err("insufficient tree edges".into())
}

/// Project case metadata and the first captured node and symbol observations.
pub(super) fn derive(
    directory: &Path,
    names: &Path,
    tree: &Path,
    words: &Path,
) -> Result<(), Box<dyn Error>> {
    let metadata_bytes = checked(
        names,
        "896c23f111ef2b3c3e796c4dd6656286ccd1915a0c27d4429d5fee55a082a0f6",
    )?;
    let table = str::from_utf8(&metadata_bytes)?;
    let mut metadata = BTreeMap::new();
    for row in table.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let [name, _columns, class, scope] = fields.as_slice() else {
            return Err("invalid original metadata".into());
        };
        if metadata.insert(*name, (*class, *scope)).is_some() {
            return Err("duplicate catalog member".into());
        }
    }
    if metadata.len() != 80 {
        return Err("expected the original 80 catalog entries".into());
    }
    let requests = checked(
        &directory.join("requests.capture"),
        "0c92be37f83397572b558d430d6a89d574095e43695f57ee64714ddc70fb2359",
    )?;
    let mut descriptors = String::new();
    for name in str::from_utf8(&requests)?.lines() {
        let (class, scope) = metadata.get(name).ok_or("unknown catalog member")?;
        writeln!(descriptors, "{class}\t{scope}")?;
    }
    let edges = tree_rows(&checked(
        tree,
        "f30e3f5bdc31ef4edd7f67f327a6868f6f7ff265420d3c701d77d9974333a41d",
    )?)?;
    let symbols = symbol_rows(&checked(
        words,
        "7ad1a6c965f019d0cbdb2c91ac0e5064b87516c0fc2d5351cbce5d1bc6083171",
    )?)?;
    fs::write(directory.join("descriptors.capture"), descriptors)?;
    fs::write(directory.join("nodes.capture"), edges)?;
    fs::write(directory.join("symbols.capture"), symbols)?;
    Ok(())
}
