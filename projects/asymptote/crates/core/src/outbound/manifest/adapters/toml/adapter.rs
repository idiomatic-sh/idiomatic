//! The manifest port, implemented with `toml`: the file is found by walking up from the start, and read whole.

use std::path::{Path, PathBuf};

use globset::{GlobBuilder, GlobMatcher};

use super::constants::{
    CURRENT, ESCAPES_ROOT, FILE, INSTALLED, NESTED, NESTED_HOOKS, NO_DIRECTORY, NO_MANIFEST,
    OUTSIDE_ROOT, SPACE, UNDECLARED,
};
use super::schemas::{manifest, written};
use crate::outbound::manifest::errors::ManifestError;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::manifest::types::{HookTable, ManifestText, Products};
use asymptote_values::domain::inputs::constants::SEPARATOR;
use asymptote_values::domain::manifest::service::{member_validity, pinned};
use asymptote_values::domain::manifest::types::{
    Group, Manifest, Member, MemberValidity, Pin, ProductRoot, Satisfaction, Version,
};

/// The TOML manifest adapter.
#[derive(Debug)]
pub(crate) struct ManifestTomlAdapter;

/// Rejects any `member` containing `..`, `**`, leading `/`, `\`, or root/prefix components before touching disk.
fn validate_member(member: &Member) -> Result<(), ManifestError> {
    if member_validity(member) == MemberValidity::Invalid {
        return Err(ManifestError::Member {
            member: member.0.to_string(),
            reason: OUTSIDE_ROOT.to_owned(),
        });
    }
    Ok(())
}

/// Checks that `candidate` exists as a directory and that its canonical path stays beneath `canonical_root`.
fn contained_directory(
    canonical_root: &Path,
    candidate: &Path,
    member: &Member,
) -> Result<Option<PathBuf>, ManifestError> {
    let resolved = match dunce::canonicalize(candidate) {
        Ok(resolved) => resolved,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(ManifestError::Unreadable {
                path: candidate.display().to_string(),
                reason: error.to_string(),
            });
        }
    };
    if !resolved.starts_with(canonical_root) {
        return Err(ManifestError::Member {
            member: member.0.to_string(),
            reason: ESCAPES_ROOT.to_owned(),
        });
    }
    Ok(resolved.is_dir().then(|| candidate.to_path_buf()))
}

/// Expands one glob `matcher` across `directories`, refusing any match or parent that escapes `canonical_root`.
fn expand_glob(
    canonical_root: &Path,
    directories: &[PathBuf],
    matcher: &GlobMatcher,
    member: &Member,
) -> Result<Vec<PathBuf>, ManifestError> {
    let mut next = Vec::new();
    for directory in directories {
        if contained_directory(canonical_root, directory, member)?.is_none() {
            continue;
        }
        let entries = match std::fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(ManifestError::Unreadable {
                    path: directory.display().to_string(),
                    reason: error.to_string(),
                });
            }
        };
        for entry in entries.flatten() {
            let named = entry.file_name();
            let candidate = entry.path();
            if candidate.is_dir()
                && matcher.is_match(Path::new(&named))
                && let Some(kept) = contained_directory(canonical_root, &candidate, member)?
            {
                next.push(kept);
            }
        }
    }
    Ok(next)
}

/// The directories `member`, relative to `root`, names: each segment without a glob character is joined as it is,
/// and each with one lists the directories at that depth that match it, rejecting any traversal or symlink escape.
pub(super) fn expand(root: &Path, member: &Member) -> Result<Vec<PathBuf>, ManifestError> {
    validate_member(member)?;
    let canonical_root = dunce::canonicalize(root).map_err(|error| ManifestError::Unreadable {
        path: root.display().to_string(),
        reason: error.to_string(),
    })?;
    let mut found = vec![root.to_path_buf()];
    for segment in member
        .0
        .split('/')
        .filter(|segment| !segment.is_empty() && *segment != CURRENT)
    {
        if segment.contains(['*', '?', '[', '{']) {
            let matcher = GlobBuilder::new(segment)
                .literal_separator(true)
                .build()
                .map_err(|error| ManifestError::Member {
                    member: member.0.to_string(),
                    reason: error.kind().to_string(),
                })?
                .compile_matcher();
            found = expand_glob(&canonical_root, &found, &matcher, member)?;
        } else {
            let mut next = Vec::with_capacity(found.len());
            for directory in &found {
                let joined = directory.join(segment);
                if let Some(kept) = contained_directory(&canonical_root, &joined, member)? {
                    next.push(kept);
                }
            }
            found = next;
        }
    }
    found.sort();
    Ok(found)
}

impl ManifestPort for ManifestTomlAdapter {
    fn find(&self, start: &ProductRoot) -> Result<ProductRoot, ManifestError> {
        let found = Path::new(&*start.0)
            .ancestors()
            .find(|directory| directory.join(FILE).is_file())
            .map(|directory| ProductRoot(directory.display().to_string().into()))
            .ok_or_else(|| ManifestError::Missing {
                start: start.0.to_string(),
            })?;
        // Every command finds its product first: one the workspace root pins to another asymptote stops here, before
        // anything is read or written.
        let top = Path::new(&*found.0)
            .ancestors()
            .filter(|directory| directory.join(FILE).is_file())
            .last()
            .map_or_else(
                || found.clone(),
                |top| ProductRoot(top.display().to_string().into()),
            );
        if let Pin::Pinned(needed) = self.read(&top)?.asymptote
            && pinned(&needed, &Version(INSTALLED.into())) == Satisfaction::Unmet
        {
            return Err(ManifestError::Pinned {
                needed: needed.0.to_string(),
                installed: INSTALLED.to_owned(),
            });
        }
        Ok(found)
    }

    fn read(&self, root: &ProductRoot) -> Result<Manifest, ManifestError> {
        let base = Path::new(&*root.0);
        // The manifest as the person reads it in a message: its directory and the file joined by `/` on every platform.
        let shown = || format!("{}{SEPARATOR}{FILE}", base.display());
        let text = std::fs::read_to_string(base.join(FILE)).map_err(|error| {
            ManifestError::Unreadable {
                path: shown(),
                reason: error.to_string(),
            }
        })?;
        let read = manifest(&text).map_err(|reason| ManifestError::Shape {
            path: shown(),
            reason,
        })?;
        Ok(read)
    }

    fn parse(&self, text: &ManifestText) -> Result<Manifest, ManifestError> {
        manifest(&text.0).map_err(|reason| ManifestError::Shape {
            path: FILE.to_owned(),
            reason,
        })
    }

    fn members(&self, root: &ProductRoot) -> Result<Products, ManifestError> {
        let base = Path::new(&*root.0);
        let manifest = self.read(root)?;
        if manifest.members.is_empty() {
            return Ok(Products::default());
        }
        if base
            .ancestors()
            .skip(1)
            .any(|directory| directory.join(FILE).is_file())
        {
            return Err(ManifestError::NotRoot {
                path: format!("{}{SEPARATOR}{FILE}", base.display()),
            });
        }
        let mut members = std::collections::BTreeSet::new();
        for member in &manifest.members {
            let directories = expand(base, member)?;
            if directories.is_empty() {
                return Err(ManifestError::Member {
                    member: member.0.to_string(),
                    reason: NO_DIRECTORY.to_owned(),
                });
            }
            members.extend(directories);
        }
        let mut roots = Vec::with_capacity(members.len());
        for directory in members {
            // Joined by `/` on every platform: it names the member in a message as the manifest wrote it.
            let mut label = String::new();
            for part in directory
                .strip_prefix(base)
                .unwrap_or(&directory)
                .components()
            {
                if !label.is_empty() {
                    label.push(SEPARATOR);
                }
                label.push_str(&part.as_os_str().to_string_lossy());
            }
            let member = ProductRoot(directory.display().to_string().into());
            if !directory.join(FILE).is_file() {
                return Err(ManifestError::Member {
                    member: label,
                    reason: NO_MANIFEST.to_owned(),
                });
            }
            let read = self.read(&member)?;
            if !read.members.is_empty() {
                return Err(ManifestError::Member {
                    member: label,
                    reason: NESTED.to_owned(),
                });
            }
            if !read.hooks.is_empty() {
                return Err(ManifestError::Member {
                    member: label,
                    reason: NESTED_HOOKS.to_owned(),
                });
            }
            roots.push(member);
        }
        Ok(Products(roots))
    }

    fn topmost(&self, start: &ProductRoot) -> Result<ProductRoot, ManifestError> {
        let nearest = self.find(start)?;
        let top = Path::new(&*nearest.0)
            .ancestors()
            .filter(|directory| directory.join(FILE).is_file())
            .last()
            .map_or_else(|| nearest.0.to_string(), |top| top.display().to_string());
        Ok(ProductRoot(top.into()))
    }

    fn hooks(&self, start: &ProductRoot) -> Result<HookTable, ManifestError> {
        let root = self.topmost(start)?;
        let manifest = self.read(&root)?;
        let mapped = manifest.hooks.clone();
        let mut declared: Vec<Group> = manifest
            .tools
            .iter()
            .flat_map(|tool| tool.groups.iter().cloned())
            .collect();
        for member in self.members(&root)?.0 {
            declared.extend(
                self.read(&member)?
                    .tools
                    .iter()
                    .flat_map(|tool| tool.groups.iter().cloned()),
            );
        }
        if declared.is_empty() {
            return Ok(HookTable(mapped));
        }
        for each in &mapped {
            if let Some(missing) = each.groups.iter().find(|group| !declared.contains(group)) {
                return Err(ManifestError::Hook {
                    hook: each.name.0.to_string(),
                    reason: [UNDECLARED, &*missing.0].join(SPACE),
                });
            }
        }
        Ok(HookTable(mapped))
    }

    fn create(&self, root: &ProductRoot, manifest: &Manifest) -> Result<(), ManifestError> {
        let path = Path::new(&*root.0).join(FILE);
        // The manifest as the person reads it in a message: its directory and the file joined by `/` on every platform.
        let shown = || format!("{}{SEPARATOR}{FILE}", Path::new(&*root.0).display());
        let text = written(manifest).map_err(|reason| ManifestError::Shape {
            path: shown(),
            reason,
        })?;
        let unwritable = |error: std::io::Error| ManifestError::Unwritable {
            path: shown(),
            reason: error.to_string(),
        };
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(unwritable)?;
        std::io::Write::write_all(&mut file, text.as_bytes()).map_err(unwritable)
    }
}
