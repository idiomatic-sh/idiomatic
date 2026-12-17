//! Kind indexing over `Elements` and the `kinds!` vocabulary numbering macro.
//!
//! A language's kind enum combines its nodes, tokens, optional extras, and an optional further
//! vocabulary. Each enum is `#[repr(u16)]` with consecutive discriminants starting at `0`, an
//! inherent `const fn from_repr(u16) -> Option<Self>`, and `Into<&'static str>`. A kind's number
//! is its variant's cast to `u16`: the compiler's cast lints leave the casts of a macro to the
//! crate that defines it, and this crate's own expansions, in its tests, allow them.
use super::interface::KindIndexServicePort;
#[cfg(test)]
use crate::author::concepts::element_reads::types::Elements;
use crate::connection::concepts::vocabulary::types::WalkKinds;
use instrumentation::{Instruments, PointName};
use ryo_table::table::types::NameText;
#[cfg(test)]
use ryo_table::table::types::{Count, Position};

/// Collect grammar names using the worker that requested the vocabulary.
#[derive(Clone, Debug)]
pub(super) struct KindIndexService<I: Instruments> {
    /// Borrowed from the walk constructing the vocabulary.
    instruments: I,
}

impl<I: Instruments> KindIndexService<I> {
    /// Bind the registering walk's worker.
    #[must_use = "use the bound collector to assemble grammar names"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> KindIndexServicePort for KindIndexService<I> {
    fn collect_names(&self, names: impl Iterator<Item = NameText<'static>>) -> WalkKinds {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(KindIndexService.collect_names)
            )),
            || WalkKinds(names.collect()),
        )
    }
}

/// Generates `kind_bits`, `kind_of`, `kind_name`, `kinds`, and `kind_names` for a language's kind vocabulary.
///
/// A provider can place the pure code conversions with its types using
/// `kinds!(@codes pub(super) Kind { ... } unknown ...)`. In the measuring
/// service, import the types module and invoke `kinds!(@names pub(super), types)`.
/// The service module owns the `kind_names` point in either layout.
#[macro_export]
macro_rules! kinds {
    ($vis:vis $kind:ident { $($variants:tt)* } unknown $unknown:expr) => {
        $crate::kinds!(@codes $vis $kind { $($variants)* } unknown $unknown);
        $crate::kinds!(@names $vis);
    };
    (@names $vis:vis) => {
        $crate::kinds!(@names $vis, self);
    };
    (@names $vis:vis, $module:ident) => {
        /// Collect names in numeric order under the registering walk's instruments.
        $vis fn kind_names(instruments: &impl ::instrumentation::Instruments) -> $crate::connection::concepts::vocabulary::types::WalkKinds {
            // Vocabulary can be read during setup for a relation. Record a span
            // without opening another lending dispatch alongside that relation.
            let start = instruments.enter(::instrumentation::PointName::from(concat!(
                module_path!(), stringify!(::), stringify!(kind_names)
            )));
            let names = $crate::author::concepts::kind_index::interface::KindIndexServicePort::collect_names(&$crate::author::concepts::kind_index::factory::new(instruments.clone()),$module::kinds().map($module::kind_name));
            instruments.leave(start, &[]);
            names
        }
    };
    (@count $enum:ident) => {{
        let mut count = 0_u16;
        while let ::core::option::Option::Some(variant) = $enum::from_repr(count) {
            ::core::assert!(
                (variant as u16) == count,
                "kinds! enum discriminants must be contiguous starting at 0",
            );
            match count.checked_add(1_u16) {
                ::core::option::Option::Some(next) => count = next,
                ::core::option::Option::None => {
                    ::core::panic!("kinds! enum variant count exceeds u16::MAX");
                }
            }
        }
        ::core::assert!(
            $enum::from_repr(count).is_none(),
            "kinds! enum from_repr(count) must be None",
        );
        count
    }};
    (@checked_add $left:expr, $right:expr) => {
        match ($left).checked_add($right) {
            ::core::option::Option::Some(sum) => sum,
            ::core::option::Option::None => ::core::panic!("kinds! total exceeds u16::MAX"),
        }
    };
    (@assert_limit $total:expr) => {
        const _: () = ::core::assert!(($total as usize) <= ::ryo_tree::tree_read::types::KindBits::KIND_LIMIT.0, "kinds! total vocabulary size exceeds KIND_LIMIT");
    };
    (@codes $vis:vis $kind:ident { Node($node:ident), Token($token:ident), Extra($extra:ident) $(,)? } unknown $unknown:expr) => {
        /// Numeric grammar kind stored in the tree: nodes first, then tokens, then extras.
        #[must_use]
        $vis const fn kind_bits(kind: $kind) -> ::ryo_tree::tree_read::types::KindBits {
            const NODES: u16 = $crate::kinds!(@count $node);
            const TOKENS: u16 = $crate::kinds!(@count $token);
            const EXTRAS_COUNT: u16 = $crate::kinds!(@count $extra);
            const EXTRAS: u16 = $crate::kinds!(@checked_add NODES, TOKENS);
            const TOTAL: u16 = $crate::kinds!(@checked_add EXTRAS, EXTRAS_COUNT);
            $crate::kinds!(@assert_limit TOTAL);
            let raw: u16 = match kind {
                $kind::Node(node) => node as u16,
                $kind::Token(token) => NODES + (token as u16),
                $kind::Extra(extra) => EXTRAS + (extra as u16),
            };
            ::ryo_tree::tree_read::types::KindBits(raw)
        }

        /// Decodes a numeric grammar kind back into `$kind`, falling back to `$unknown`.
        #[must_use]
        $vis fn kind_of(bits: ::ryo_tree::tree_read::types::KindBits) -> $kind {
            const NODES: u16 = $crate::kinds!(@count $node);
            const EXTRAS: u16 = $crate::kinds!(@checked_add NODES, $crate::kinds!(@count $token));
            let number = u16::from(bits);
            let found = if number < NODES {
                $node::from_repr(number).map($kind::Node)
            } else if number < EXTRAS {
                $token::from_repr(number - NODES).map($kind::Token)
            } else {
                $extra::from_repr(number - EXTRAS).map($kind::Extra)
            };
            found.unwrap_or($unknown)
        }

        /// Returns the static vocabulary spelling of `kind`.
        #[must_use]
        $vis fn kind_name(kind: $kind) -> ::ryo_table::table::types::NameText<'static> {
            let text: &'static str = match kind {
                $kind::Node(node) => node.into(),
                $kind::Token(token) => token.into(),
                $kind::Extra(extra) => extra.into(),
            };
            ::ryo_table::table::types::NameText::from(text)
        }

        /// Iterates every kind in ascending numeric order.
        $vis fn kinds() -> impl ::core::iter::Iterator<Item = $kind> {
            const NODES: u16 = $crate::kinds!(@count $node);
            const TOKENS: u16 = $crate::kinds!(@count $token);
            const EXTRAS: u16 = $crate::kinds!(@count $extra);
            (0_u16..NODES)
                .filter_map($node::from_repr)
                .map($kind::Node)
                .chain((0_u16..TOKENS).filter_map($token::from_repr).map($kind::Token))
                .chain((0_u16..EXTRAS).filter_map($extra::from_repr).map($kind::Extra))
        }
    };
    (@codes $vis:vis $kind:ident { Node($node:ident), Token($token:ident), Extra($extra:ident), $more:ident($further:ident) $(,)? } unknown $unknown:expr) => {
        /// Numeric grammar kind stored in the tree: nodes, tokens, extras, then the further vocabulary.
        #[must_use]
        $vis const fn kind_bits(kind: $kind) -> ::ryo_tree::tree_read::types::KindBits {
            const NODES: u16 = $crate::kinds!(@count $node);
            const TOKENS: u16 = $crate::kinds!(@count $token);
            const EXTRAS_COUNT: u16 = $crate::kinds!(@count $extra);
            const FURTHER_COUNT: u16 = $crate::kinds!(@count $further);
            const EXTRAS: u16 = $crate::kinds!(@checked_add NODES, TOKENS);
            const FURTHER: u16 = $crate::kinds!(@checked_add EXTRAS, EXTRAS_COUNT);
            const TOTAL: u16 = $crate::kinds!(@checked_add FURTHER, FURTHER_COUNT);
            $crate::kinds!(@assert_limit TOTAL);
            let raw: u16 = match kind {
                $kind::Node(node) => node as u16,
                $kind::Token(token) => NODES + (token as u16),
                $kind::Extra(extra) => EXTRAS + (extra as u16),
                $kind::$more(further) => FURTHER + (further as u16),
            };
            ::ryo_tree::tree_read::types::KindBits(raw)
        }

        /// Decodes a numeric grammar kind back into `$kind`, falling back to `$unknown`.
        #[must_use]
        $vis fn kind_of(bits: ::ryo_tree::tree_read::types::KindBits) -> $kind {
            const NODES: u16 = $crate::kinds!(@count $node);
            const EXTRAS: u16 = $crate::kinds!(@checked_add NODES, $crate::kinds!(@count $token));
            const FURTHER: u16 = $crate::kinds!(@checked_add EXTRAS, $crate::kinds!(@count $extra));
            let number = u16::from(bits);
            let found = if number < NODES {
                $node::from_repr(number).map($kind::Node)
            } else if number < EXTRAS {
                $token::from_repr(number - NODES).map($kind::Token)
            } else if number < FURTHER {
                $extra::from_repr(number - EXTRAS).map($kind::Extra)
            } else {
                $further::from_repr(number - FURTHER).map($kind::$more)
            };
            found.unwrap_or($unknown)
        }

        /// Returns the static vocabulary spelling of `kind`.
        #[must_use]
        $vis fn kind_name(kind: $kind) -> ::ryo_table::table::types::NameText<'static> {
            let text: &'static str = match kind {
                $kind::Node(node) => node.into(),
                $kind::Token(token) => token.into(),
                $kind::Extra(extra) => extra.into(),
                $kind::$more(further) => further.into(),
            };
            ::ryo_table::table::types::NameText::from(text)
        }

        /// Iterates every kind in ascending numeric order.
        $vis fn kinds() -> impl ::core::iter::Iterator<Item = $kind> {
            const NODES: u16 = $crate::kinds!(@count $node);
            const TOKENS: u16 = $crate::kinds!(@count $token);
            const EXTRAS: u16 = $crate::kinds!(@count $extra);
            const FURTHER: u16 = $crate::kinds!(@count $further);
            (0_u16..NODES)
                .filter_map($node::from_repr)
                .map($kind::Node)
                .chain((0_u16..TOKENS).filter_map($token::from_repr).map($kind::Token))
                .chain((0_u16..EXTRAS).filter_map($extra::from_repr).map($kind::Extra))
                .chain((0_u16..FURTHER).filter_map($further::from_repr).map($kind::$more))
        }
    };
    (@codes $vis:vis $kind:ident { Node($node:ident), Token($token:ident) $(,)? } unknown $unknown:expr) => {
        /// Numeric grammar kind stored in the tree: nodes first, then tokens.
        #[must_use]
        $vis const fn kind_bits(kind: $kind) -> ::ryo_tree::tree_read::types::KindBits {
            const NODES: u16 = $crate::kinds!(@count $node);
            const TOKENS: u16 = $crate::kinds!(@count $token);
            const TOTAL: u16 = $crate::kinds!(@checked_add NODES, TOKENS);
            $crate::kinds!(@assert_limit TOTAL);
            let raw: u16 = match kind {
                $kind::Node(node) => node as u16,
                $kind::Token(token) => NODES + (token as u16),
            };
            ::ryo_tree::tree_read::types::KindBits(raw)
        }

        /// Decodes a numeric grammar kind back into `$kind`, falling back to `$unknown`.
        #[must_use]
        $vis fn kind_of(bits: ::ryo_tree::tree_read::types::KindBits) -> $kind {
            const NODES: u16 = $crate::kinds!(@count $node);
            let number = u16::from(bits);
            let found = if number < NODES {
                $node::from_repr(number).map($kind::Node)
            } else {
                $token::from_repr(number - NODES).map($kind::Token)
            };
            found.unwrap_or($unknown)
        }

        /// Returns the static vocabulary spelling of `kind`.
        #[must_use]
        $vis fn kind_name(kind: $kind) -> ::ryo_table::table::types::NameText<'static> {
            let text: &'static str = match kind {
                $kind::Node(node) => node.into(),
                $kind::Token(token) => token.into(),
            };
            ::ryo_table::table::types::NameText::from(text)
        }

        /// Iterates every kind in ascending numeric order.
        $vis fn kinds() -> impl ::core::iter::Iterator<Item = $kind> {
            const NODES: u16 = $crate::kinds!(@count $node);
            const TOKENS: u16 = $crate::kinds!(@count $token);
            (0_u16..NODES)
                .filter_map($node::from_repr)
                .map($kind::Node)
                .chain((0_u16..TOKENS).filter_map($token::from_repr).map($kind::Token))
        }
    };
}

/// Groups element positions by kind into `kind_start`/`kind_order` for O(1) kind slicing.
#[cfg(test)]
pub(crate) fn index_kinds(elements: &mut Elements) {
    let mut starts = std::mem::take(&mut elements.inner_mut().engine.kind_start);
    let mut order = std::mem::take(&mut elements.inner_mut().engine.kind_order);
    let kinds = &elements.inner().kind.values;
    let count = kinds
        .iter()
        .copied()
        .max()
        .map_or(0_usize, |highest| usize::from(u16::from(highest)) + 1_usize);
    starts.clear();
    starts.resize(count + 1_usize, Count::from(0_usize));
    for each in kinds {
        if let Some(slot) = starts.get_mut(usize::from(u16::from(*each)) + 1_usize) {
            *slot = Count::from(usize::from(*slot) + 1_usize);
        }
    }
    let mut running = 0_usize;
    for slot in &mut starts {
        running += usize::from(*slot);
        *slot = Count::from(running);
    }
    order.clear();
    order.resize(kinds.len(), Position::from(0_u32));
    for (position, each) in kinds.iter().enumerate() {
        if let Some(slot) = starts.get_mut(usize::from(u16::from(*each))) {
            let cursor = usize::from(*slot);
            if let Some(place) = order.get_mut(cursor) {
                *place = Position::from(u32::try_from(position).unwrap_or(u32::MAX));
            }
            *slot = Count::from(cursor + 1_usize);
        }
    }
    starts.rotate_right(1_usize);
    if let Some(first) = starts.first_mut() {
        *first = Count::from(0_usize);
    }
    let written = &mut elements.inner_mut().engine;
    written.kind_start = starts;
    written.kind_order = order;
}
