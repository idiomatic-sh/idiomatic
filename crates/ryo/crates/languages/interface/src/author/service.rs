//! Entry service for the language author library and const helpers for `kinds!`.

use super::concepts::builders::service::BuildersService;
use super::concepts::decoded::service::DecodedService;
use super::concepts::element_reads::service::ElementReadsService;
use super::concepts::expansion_marks::service::ExpansionMarksService;
use super::concepts::files::service::FilesService;
use super::concepts::flow::service::FlowService;
use super::concepts::keys::service::KeysService;
use super::concepts::names::service::NamesService;
use super::concepts::notes::service::NotesService;
use super::concepts::project_context::service::ProjectContextService;
use super::concepts::shapes::service::ShapesService;
use super::concepts::symbol_table::service::SymbolTableService;
use super::concepts::targets::service::TargetsService;
use super::concepts::trees::service::TreesService;
use super::errors::FixedNamesError;
use super::types::{CheckedNames, FixedWord};
use ryo_table::NameText;
use ryo_tree::KindBits;

/// Two little-endian bytes encoding a `KindBits` value in `const` macro expansions.
type KindRawBytes = [u8; 2];

/// Enum variant count accepted by `count_to_u16` in `const` macro expansions.
type KindVariantCount = usize;

/// Narrowed 16-bit vocabulary offset produced by `count_to_u16`.
type KindOffsetWord = u16;

/// Entry hub exposing the stateless unit services of the language author library.
#[derive(Clone, Copy, Debug, Default)]
pub struct AuthorService;

impl AuthorService {
    /// Returns the stateless `BuildersService`.
    #[inline]
    #[must_use = "discarding the service drops the Builders handle"]
    pub const fn builders() -> BuildersService {
        BuildersService
    }

    /// Returns the stateless `DecodedService`.
    #[inline]
    #[must_use = "discarding the service drops the Decoded handle"]
    pub const fn decoded() -> DecodedService {
        DecodedService
    }

    /// Returns the stateless `ElementReadsService`.
    #[inline]
    #[must_use = "discarding the service drops the ElementReads handle"]
    pub const fn element_reads() -> ElementReadsService {
        ElementReadsService
    }

    /// Returns the stateless `ExpansionMarksService`.
    #[inline]
    #[must_use = "discarding the service drops the ExpansionMarks handle"]
    pub const fn expansion_marks() -> ExpansionMarksService {
        ExpansionMarksService
    }

    /// Returns the stateless `FilesService`.
    #[inline]
    #[must_use = "discarding the service drops the Files handle"]
    pub const fn files() -> FilesService {
        FilesService
    }

    /// Returns the stateless `FlowService`.
    #[inline]
    #[must_use = "discarding the service drops the Flow handle"]
    pub const fn flow() -> FlowService {
        FlowService
    }

    /// Returns the stateless `KeysService`.
    #[inline]
    #[must_use = "discarding the service drops the Keys handle"]
    pub const fn keys() -> KeysService {
        KeysService
    }

    /// Returns the stateless `NamesService`.
    #[inline]
    #[must_use = "discarding the service drops the Names handle"]
    pub const fn names() -> NamesService {
        NamesService
    }

    /// Returns the stateless `NotesService`.
    #[inline]
    #[must_use = "discarding the service drops the Notes handle"]
    pub const fn notes() -> NotesService {
        NotesService
    }

    /// Returns the stateless `ProjectContextService`.
    #[inline]
    #[must_use = "discarding the service drops the ProjectContext handle"]
    pub const fn project_context() -> ProjectContextService {
        ProjectContextService
    }

    /// Returns the stateless `ShapesService`.
    #[inline]
    #[must_use = "discarding the service drops the Shapes handle"]
    pub const fn shapes() -> ShapesService {
        ShapesService
    }

    /// Returns the stateless `SymbolTableService`.
    #[inline]
    #[must_use = "discarding the service drops the SymbolTable handle"]
    pub const fn symbol_table() -> SymbolTableService {
        SymbolTableService
    }

    /// Returns the stateless `TargetsService`.
    #[inline]
    #[must_use = "discarding the service drops the Targets handle"]
    pub const fn targets() -> TargetsService {
        TargetsService
    }

    /// Returns the stateless `TreesService`.
    #[inline]
    #[must_use = "discarding the service drops the Trees handle"]
    pub const fn trees() -> TreesService {
        TreesService
    }
}

/// Decodes two little-endian bytes into a `KindBits` inside `const` `kinds!` expansions.
#[doc(hidden)]
#[inline]
#[must_use = "discarding the decoded kind bits drops the grammar code"]
pub const fn kind_bits_from_le_bytes(bytes: KindRawBytes) -> KindBits {
    ryo_tree::tree_read::service::kind_bits_from_le_bytes(bytes)
}

/// Converts a vocabulary enum variant count into `u16` inside `const` `kinds!` expansions.
///
/// # Panics
///
/// Panics if `count` exceeds `u16::MAX` (65535).
#[doc(hidden)]
#[inline]
#[must_use = "discarding the converted count drops the kind offset"]
pub const fn count_to_u16(count: KindVariantCount) -> KindOffsetWord {
    assert!(
        count <= 65_535_usize,
        "kind vocabulary variant count exceeds u16::MAX"
    );
    let [low, high, ..] = count.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// Verifies at compile time that a `kinds!` vocabulary does not exceed `ryo_tree::KIND_LIMIT`.
///
/// # Panics
///
/// Panics if `total` exceeds `ryo_tree::KIND_LIMIT`.
#[doc(hidden)]
#[inline]
pub const fn assert_within_kind_limit(total: KindOffsetWord) {
    let mut small = 0_u16;
    let mut wide = 0_usize;
    let limit = loop {
        let candidate = ryo_table::table::service::count_from_le_bytes(wide.to_le_bytes());
        if let ryo_tree::KIND_LIMIT = candidate {
            break small;
        }
        match small.checked_add(1_u16) {
            Some(next) => {
                small = next;
                wide += 1_usize;
            }
            None => break u16::MAX,
        }
    };
    assert!(
        total <= limit,
        "kinds! total vocabulary size exceeds KIND_LIMIT",
    );
}

impl<'n> TryFrom<&'n [NameText<'n>]> for CheckedNames<'n> {
    type Error = FixedNamesError;

    fn try_from(names: &'n [NameText<'n>]) -> Result<Self, Self::Error> {
        let mut seen = hashbrown::HashMap::<&str, u32>::with_capacity(names.len());
        for (index, &name) in names.iter().enumerate() {
            let place = u32::try_from(index).unwrap_or(u32::MAX);
            let text: &str = name.into();
            if text.is_empty() {
                return Err(FixedNamesError::Empty {
                    place: FixedWord::from(place),
                });
            }
            if let Some(&first) = seen.get(text) {
                return Err(FixedNamesError::Twice {
                    first: FixedWord::from(first),
                    again: FixedWord::from(place),
                });
            }
            let _prev = seen.insert(text, place);
        }
        Ok(Self::new(names))
    }
}
