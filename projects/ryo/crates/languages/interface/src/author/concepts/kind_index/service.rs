//! Kind indexing over `Elements` and the `kinds!` vocabulary numbering macro.
//!
//! A language's kind enum combines its nodes, tokens, optional extras, and an optional further
//! vocabulary. Each enum is `#[repr(u16)]` with consecutive discriminants starting at `0`, an
//! inherent `const fn from_repr(u16) -> Option<Self>`, `PartialEq`, `Eq`, and
//! `Into<&'static str>`. A kind's number is resolved in `const fn` by matching against the
//! enum's contiguous `from_repr` constants without integer `as` casts.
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
        $vis fn kind_names(instruments: &impl $crate::Instruments) -> $crate::connection::concepts::vocabulary::types::WalkKinds {
            // Vocabulary can be read during setup for a relation. Record a span
            // without opening another lending dispatch alongside that relation.
            let start = instruments.enter($crate::PointName::from(concat!(
                module_path!(), stringify!(::), stringify!(kind_names)
            )));
            let names = $crate::author::concepts::kind_index::interface::KindIndexServicePort::collect_names(&$crate::author::concepts::kind_index::factory::new(instruments.clone()),$module::kinds().map($module::kind_name));
            instruments.leave(start, &[]);
            names
        }
    };
    (@u16_to_usize $value:expr) => {{
        let mut bits: u16 = $value;
        let mut out: usize = 0_usize;
        let mut place: usize = 1_usize;
        while bits != 0_u16 {
            if (bits & 1_u16) != 0_u16 {
                out += place;
            }
            bits >>= 1_u32;
            if bits != 0_u16 {
                place <<= 1_u32;
            }
        }
        out
    }};
    (@probe_one $enum:ident, $value:expr, $index:expr) => {{
        const CANDIDATE: $crate::author::concepts::kind_index::types::KindProbe<$enum> =
            match $enum::from_repr($index) {
                Some(variant) => {
                    $crate::author::concepts::kind_index::types::KindProbe::Present(variant)
                }
                None => $crate::author::concepts::kind_index::types::KindProbe::OutOfRange,
            };
        if let CANDIDATE = $crate::author::concepts::kind_index::types::KindProbe::Present($value) {
            return $index;
        }
    }};
    (@scan16 $enum:ident, $value:expr, $count:expr, $base:expr) => {{
        const fn scan(value: $enum, count: u16) -> u16 {
            if $base >= count {
                return u16::MAX;
            }
            $crate::kinds!(@probe_one $enum, value, $base);
            $crate::kinds!(@probe_one $enum, value, $base + 1_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 2_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 3_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 4_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 5_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 6_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 7_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 8_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 9_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 10_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 11_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 12_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 13_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 14_u16);
            $crate::kinds!(@probe_one $enum, value, $base + 15_u16);
            u16::MAX
        }
        let found = scan($value, $count);
        if found != u16::MAX {
            return found;
        }
    }};
    (@scan128 $enum:ident, $value:expr, $count:expr, $base:expr) => {{
        const fn scan(value: $enum, count: u16) -> u16 {
            if $base >= count {
                return u16::MAX;
            }
            $crate::kinds!(@scan16 $enum, value, count, $base);
            $crate::kinds!(@scan16 $enum, value, count, $base + 16_u16);
            $crate::kinds!(@scan16 $enum, value, count, $base + 32_u16);
            $crate::kinds!(@scan16 $enum, value, count, $base + 48_u16);
            $crate::kinds!(@scan16 $enum, value, count, $base + 64_u16);
            $crate::kinds!(@scan16 $enum, value, count, $base + 80_u16);
            $crate::kinds!(@scan16 $enum, value, count, $base + 96_u16);
            $crate::kinds!(@scan16 $enum, value, count, $base + 112_u16);
            u16::MAX
        }
        let found = scan($value, $count);
        if found != u16::MAX {
            return found;
        }
    }};
    (@index $enum:ident, $value:expr, $count:expr) => {{
        const fn find(value: $enum, count: u16) -> u16 {
            $crate::kinds!(@scan128 $enum, value, count, 0_u16);
            $crate::kinds!(@scan128 $enum, value, count, 128_u16);
            $crate::kinds!(@scan128 $enum, value, count, 256_u16);
            $crate::kinds!(@scan128 $enum, value, count, 384_u16);
            $crate::kinds!(@scan128 $enum, value, count, 512_u16);
            $crate::kinds!(@scan128 $enum, value, count, 640_u16);
            $crate::kinds!(@scan128 $enum, value, count, 768_u16);
            $crate::kinds!(@scan128 $enum, value, count, 896_u16);
            u16::MAX
        }
        let found = find($value, $count);
        ::core::assert!(
            found != u16::MAX,
            "kinds! enum variant must appear in contiguous 0..count from_repr",
        );
        found
    }};
    (@count $enum:ident) => {
        const {
            let mut count = 0_u16;
            while let Some(_) = $enum::from_repr(count) {
                match count.checked_add(1_u16) {
                    Some(next) => count = next,
                    None => {
                        ::core::panic!("kinds! enum variant count exceeds u16::MAX");
                    }
                }
                ::core::assert!(
                    $crate::kinds!(@u16_to_usize count) <= $crate::KindBits::KIND_LIMIT.0,
                    "kinds! enum variant count exceeds KIND_LIMIT",
                );
            }
            ::core::assert!(
                $enum::from_repr(count).is_none(),
                "kinds! enum from_repr(count) must be None",
            );
            let mut checked = 0_u16;
            while checked < count {
                if let Some(variant) = $enum::from_repr(checked) {
                    ::core::assert!(
                        $crate::kinds!(@index $enum, variant, count) == checked,
                        "kinds! enum discriminants must be contiguous starting at 0",
                    );
                } else {
                    ::core::panic!("kinds! enum from_repr returned None below count");
                }
                checked += 1_u16;
            }
            count
        }
    };
    (@checked_add $left:expr, $right:expr) => {
        match ($left).checked_add($right) {
            Some(sum) => sum,
            None => ::core::panic!("kinds! total exceeds u16::MAX"),
        }
    };
    (@assert_limit $total:expr) => {
        const _: () = ::core::assert!(
            $crate::kinds!(@u16_to_usize $total) <= $crate::KindBits::KIND_LIMIT.0,
            "kinds! total vocabulary size exceeds KIND_LIMIT",
        );
    };
    (@codes $vis:vis $kind:ident { Node($node:ident), Token($token:ident), Extra($extra:ident) $(,)? } unknown $unknown:expr) => {
        /// Numeric grammar kind stored in the tree: nodes first, then tokens, then extras.
        #[must_use]
        $vis const fn kind_bits(kind: $kind) -> $crate::KindBits {
            const NODES: u16 = $crate::kinds!(@count $node);
            const TOKENS: u16 = $crate::kinds!(@count $token);
            const EXTRAS_COUNT: u16 = $crate::kinds!(@count $extra);
            const EXTRAS: u16 = $crate::kinds!(@checked_add NODES, TOKENS);
            const TOTAL: u16 = $crate::kinds!(@checked_add EXTRAS, EXTRAS_COUNT);
            $crate::kinds!(@assert_limit TOTAL);
            let raw: u16 = match kind {
                $kind::Node(node) => $crate::kinds!(@index $node, node, NODES),
                $kind::Token(token) => NODES + $crate::kinds!(@index $token, token, TOKENS),
                $kind::Extra(extra) => EXTRAS + $crate::kinds!(@index $extra, extra, EXTRAS_COUNT),
            };
            $crate::KindBits(raw)
        }

        /// Decodes a numeric grammar kind back into `$kind`, returning `Err(bits)` on an invalid code.
        $vis fn kind_of(bits: $crate::KindBits) -> ::core::result::Result<$kind, $crate::KindBits> {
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
            found.ok_or(bits)
        }

        /// Returns the static vocabulary spelling of `kind`.
        #[must_use]
        $vis fn kind_name(kind: $kind) -> $crate::NameText<'static> {
            let text: &'static str = match kind {
                $kind::Node(node) => node.into(),
                $kind::Token(token) => token.into(),
                $kind::Extra(extra) => extra.into(),
            };
            $crate::NameText::from(text)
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
        $vis const fn kind_bits(kind: $kind) -> $crate::KindBits {
            const NODES: u16 = $crate::kinds!(@count $node);
            const TOKENS: u16 = $crate::kinds!(@count $token);
            const EXTRAS_COUNT: u16 = $crate::kinds!(@count $extra);
            const FURTHER_COUNT: u16 = $crate::kinds!(@count $further);
            const EXTRAS: u16 = $crate::kinds!(@checked_add NODES, TOKENS);
            const FURTHER: u16 = $crate::kinds!(@checked_add EXTRAS, EXTRAS_COUNT);
            const TOTAL: u16 = $crate::kinds!(@checked_add FURTHER, FURTHER_COUNT);
            $crate::kinds!(@assert_limit TOTAL);
            let raw: u16 = match kind {
                $kind::Node(node) => $crate::kinds!(@index $node, node, NODES),
                $kind::Token(token) => NODES + $crate::kinds!(@index $token, token, TOKENS),
                $kind::Extra(extra) => EXTRAS + $crate::kinds!(@index $extra, extra, EXTRAS_COUNT),
                $kind::$more(further) => {
                    FURTHER + $crate::kinds!(@index $further, further, FURTHER_COUNT)
                }
            };
            $crate::KindBits(raw)
        }

        /// Decodes a numeric grammar kind back into `$kind`, returning `Err(bits)` on an invalid code.
        $vis fn kind_of(bits: $crate::KindBits) -> ::core::result::Result<$kind, $crate::KindBits> {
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
            found.ok_or(bits)
        }

        /// Returns the static vocabulary spelling of `kind`.
        #[must_use]
        $vis fn kind_name(kind: $kind) -> $crate::NameText<'static> {
            let text: &'static str = match kind {
                $kind::Node(node) => node.into(),
                $kind::Token(token) => token.into(),
                $kind::Extra(extra) => extra.into(),
                $kind::$more(further) => further.into(),
            };
            $crate::NameText::from(text)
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
        $vis const fn kind_bits(kind: $kind) -> $crate::KindBits {
            const NODES: u16 = $crate::kinds!(@count $node);
            const TOKENS: u16 = $crate::kinds!(@count $token);
            const TOTAL: u16 = $crate::kinds!(@checked_add NODES, TOKENS);
            $crate::kinds!(@assert_limit TOTAL);
            let raw: u16 = match kind {
                $kind::Node(node) => $crate::kinds!(@index $node, node, NODES),
                $kind::Token(token) => NODES + $crate::kinds!(@index $token, token, TOKENS),
            };
            $crate::KindBits(raw)
        }

        /// Decodes a numeric grammar kind back into `$kind`, returning `Err(bits)` on an invalid code.
        $vis fn kind_of(bits: $crate::KindBits) -> ::core::result::Result<$kind, $crate::KindBits> {
            const NODES: u16 = $crate::kinds!(@count $node);
            let number = u16::from(bits);
            let found = if number < NODES {
                $node::from_repr(number).map($kind::Node)
            } else {
                $token::from_repr(number - NODES).map($kind::Token)
            };
            found.ok_or(bits)
        }

        /// Returns the static vocabulary spelling of `kind`.
        #[must_use]
        $vis fn kind_name(kind: $kind) -> $crate::NameText<'static> {
            let text: &'static str = match kind {
                $kind::Node(node) => node.into(),
                $kind::Token(token) => token.into(),
            };
            $crate::NameText::from(text)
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
    let mut starts = std::mem::take(&mut elements.0.engine.kind_start);
    let mut order = std::mem::take(&mut elements.0.engine.kind_order);
    let kinds = &elements.0.kind.values;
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
    let written = &mut elements.0.engine;
    written.kind_start = starts;
    written.kind_order = order;
}
