//! The manifest port, implemented with `toml`: the file is found by walking up from the start, and read whole.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use globset::{GlobBuilder, GlobMatcher};

use super::constants::{
    CURRENT, ESCAPES_ROOT, FILE, INSTALLED, NESTED_HOOKS, NESTED_PIN, NO_DIRECTORY, NO_MANIFEST,
    OUTSIDE_ROOT, SPACE, UNDECLARED,
};
use super::schemas::{manifest, written};
use crate::outbound::manifest::errors::ManifestError;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::manifest::types::{HookTable, Products};
use asymptote_values::domain::inputs::constants::SEPARATOR;
use asymptote_values::domain::manifest::service::{member_validity, pinned};
use asymptote_values::domain::manifest::types::{
    Group, Manifest, Member, MemberValidity, Pin, ProductPath, ProductRoot, Satisfaction, Version,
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

/// Canonicalizes `path`, turning OS errors into `ManifestError::Unreadable`.
fn canonicalize_path(path: &Path) -> Result<PathBuf, ManifestError> {
    dunce::canonicalize(path).map_err(|error| ManifestError::Unreadable {
        path: path.display().to_string(),
        reason: error.to_string(),
    })
}

/// The directories `member`, relative to `root`, names: each segment without a glob character is joined as it is,
/// and each with one lists the directories at that depth that match it, rejecting any traversal or symlink escape.
pub(super) fn expand(root: &Path, member: &Member) -> Result<Vec<PathBuf>, ManifestError> {
    validate_member(member)?;
    let canonical_root = canonicalize_path(root)?;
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

/// The path of `directory` relative to `base`, joined by `/` on every platform.
fn relative_label(base: &Path, directory: &Path) -> ProductPath {
    let mut label = String::new();
    let stripped = match directory.strip_prefix(base) {
        Ok(relative) => relative,
        Err(_) => directory,
    };
    for part in stripped.components() {
        if !label.is_empty() {
            label.push(SEPARATOR);
        }
        label.push_str(&part.as_os_str().to_string_lossy());
    }
    ProductPath(label.into())
}

/// Names `member` relative to `base`, prefixing `current`'s path when declared in a nested manifest.
fn member_label(base: &Path, current: &Path, member: &Member) -> Member {
    let prefix = relative_label(base, current);
    if prefix.0.is_empty() {
        member.clone()
    } else {
        Member(format!("{}{SEPARATOR}{}", prefix.0, member.0).into())
    }
}

/// Expands `pattern` beneath `current`, qualifying member errors relative to `base`.
fn expand_at(base: &Path, current: &Path, pattern: &Member) -> Result<Vec<PathBuf>, ManifestError> {
    let directories = expand(current, pattern).map_err(|error| {
        if let ManifestError::Member { reason, .. } = error {
            ManifestError::Member {
                member: member_label(base, current, pattern).0.to_string(),
                reason,
            }
        } else {
            error
        }
    })?;
    if directories.is_empty() {
        return Err(ManifestError::Member {
            member: member_label(base, current, pattern).0.to_string(),
            reason: NO_DIRECTORY.to_owned(),
        });
    }
    Ok(directories)
}

/// Expands all `patterns` declared in `current` into sorted directories beneath `base`.
fn expand_level(
    base: &Path,
    current: &Path,
    patterns: &[Member],
) -> Result<BTreeSet<PathBuf>, ManifestError> {
    let mut directories = BTreeSet::new();
    for pattern in patterns {
        directories.extend(expand_at(base, current, pattern)?);
    }
    Ok(directories)
}

/// Refuses topmost-only manifest settings (`[hooks]` and `asymptote` version pin) inside a nested member.
fn reject_nested_root_keys(label: &ProductPath, read: &Manifest) -> Result<(), ManifestError> {
    if !read.hooks.is_empty() {
        return Err(ManifestError::Member {
            member: label.0.to_string(),
            reason: NESTED_HOOKS.to_owned(),
        });
    }
    if matches!(read.asymptote, Pin::Pinned(_)) {
        return Err(ManifestError::Member {
            member: label.0.to_string(),
            reason: NESTED_PIN.to_owned(),
        });
    }
    Ok(())
}

/// Reads and validates one discovered workspace member directory beneath `base`.
fn read_member(
    adapter: &ManifestTomlAdapter,
    base: &Path,
    directory: &Path,
) -> Result<Manifest, ManifestError> {
    let label = relative_label(base, directory);
    if !directory.join(FILE).is_file() {
        return Err(ManifestError::Member {
            member: label.0.to_string(),
            reason: NO_MANIFEST.to_owned(),
        });
    }
    let member = ProductRoot(directory.display().to_string().into());
    let read = adapter.read(&member)?;
    reject_nested_root_keys(&label, &read)?;
    Ok(read)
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
        let canonical_found = canonicalize_path(Path::new(&*found.0))?;
        let canonical_top = canonicalize_path(Path::new(&*top.0))?;
        if canonical_found != canonical_top {
            let read = self.read(&found)?;
            reject_nested_root_keys(&relative_label(&canonical_top, &canonical_found), &read)?;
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

    fn members(&self, root: &ProductRoot) -> Result<Products, ManifestError> {
        let base = Path::new(&*root.0);
        let manifest = self.read(root)?;
        if manifest.members.is_empty() {
            return Ok(Products::default());
        }
        let canonical_base = canonicalize_path(base)?;
        let mut visited = BTreeSet::from([canonical_base]);
        let mut discovered = BTreeSet::new();
        let mut pending = VecDeque::from([(base.to_path_buf(), manifest.members)]);
        while let Some((current, patterns)) = pending.pop_front() {
            for directory in expand_level(base, &current, &patterns)? {
                let canonical = canonicalize_path(&directory)?;
                if !visited.insert(canonical) {
                    continue;
                }
                let read = read_member(self, base, &directory)?;
                if !read.tools.is_empty() || read.members.is_empty() {
                    let _: bool = discovered.insert(directory.clone());
                }
                if !read.members.is_empty() {
                    pending.push_back((directory, read.members));
                }
            }
        }
        let roots = discovered
            .into_iter()
            .map(|directory| ProductRoot(directory.display().to_string().into()))
            .collect();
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
