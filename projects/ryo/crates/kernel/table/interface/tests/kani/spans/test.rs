use ryo_table::table::types::{ByteSpan, Count, Half};

// SpanInterval -> CheckedSpan requires two individually valid spans before
// absence can propagate. Check that composing the packed halves preserves
// the same bounds as composing the original offsets.
fn check_interval(left_start: u32, left_end: u32, right_start: u32, right_end: u32, len: usize) {
    let left = crate::packed(crate::span(left_start, left_end));
    let right = crate::packed(crate::span(right_start, right_end));
    let missing = crate::packed(ByteSpan::NO_SPAN);
    let source_len = Count::from(len);
    let low = u64::from(u32::MAX);
    let valid = |word| {
        let bits = u64::from(word);
        let end = bits & low;
        word == missing
            || (bits >> u32::BITS <= end
                && usize::try_from(end).is_ok_and(|n| n <= usize::from(source_len)))
    };
    let joined = (u64::from(left) & !low) | (u64::from(right) & low);
    let result = if !valid(left) || !valid(right) {
        None
    } else if left == missing || right == missing {
        Some(ByteSpan::NO_SPAN)
    } else if joined >> u32::BITS <= joined & low {
        Some(crate::decoded(joined.into()))
    } else {
        None
    };

    let absent = (u32::MAX, 0);
    let in_bounds = |start, end| {
        (start, end) == absent || (start <= end && usize::try_from(end).is_ok_and(|n| n <= len))
    };
    if !in_bounds(left_start, left_end) || !in_bounds(right_start, right_end) {
        assert_eq!(result, None, "invalid input");
    } else if (left_start, left_end) == absent || (right_start, right_end) == absent {
        assert_eq!(result, Some(ByteSpan::NO_SPAN), "missing input");
    } else {
        assert_eq!(
            result,
            (left_start <= right_end).then(|| crate::span(left_start, right_end)),
            "ordered composition"
        );
    }
}

#[cfg(kani)]
#[kani::proof]
fn interval_checks_both_inputs_before_absence() {
    check_interval(
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
    );
}

// MatchRange -> AbsoluteSpan must fit both sums into the stored offsets.
fn check_match(base: usize, start: usize, end: usize) {
    let offset = |relative| u32::try_from(base.checked_add(relative)?).ok();
    let result = offset(start)
        .zip(offset(end))
        .map(|(first, last)| crate::packed(crate::span(first, last)));
    let wide = |n: usize| u128::try_from(n).expect("usize fits u128");
    let first = wide(base) + wide(start);
    let last = wide(base) + wide(end);
    if first > u128::from(u32::MAX) || last > u128::from(u32::MAX) {
        assert_eq!(result, None, "offset overflow");
    } else {
        let range = crate::decoded(result.expect("both offsets fit"));
        assert_eq!(u128::from(u32::from(range.start)), first, "absolute start");
        assert_eq!(u128::from(u32::from(range.end)), last, "absolute end");
        if start <= end {
            assert_ne!(range, ByteSpan::NO_SPAN, "ordered match is present");
            assert_eq!(last - first, wide(end - start), "match length");
        }
    }
}

#[cfg(kani)]
#[kani::proof]
fn absolute_offsets_never_wrap_or_truncate() {
    check_match(kani::any(), kani::any(), kani::any());
}

// SpanBytes distinguishes absence from an invalid slice and a valid empty slice.
fn check_slice(data: &[u8], start: u32, end: u32) {
    let range = crate::decoded(crate::packed(crate::span(start, end)));
    let index = |offset| usize::from(Half::from(u32::from(offset)));
    let slice = data.get(index(range.start)..index(range.end));
    if range == ByteSpan::NO_SPAN {
        assert_eq!((start, end), (u32::MAX, 0), "missing endpoints");
        assert!(slice.is_none(), "no bytes outside source");
    } else if start <= end && usize::try_from(end).is_ok_and(|n| n <= data.len()) {
        let bytes = slice.expect("valid source range");
        assert_eq!(
            bytes.len(),
            usize::try_from(end - start).expect("length fits"),
            "slice length"
        );
        for (i, byte) in bytes.iter().enumerate() {
            assert_eq!(
                *byte,
                data[usize::try_from(start).expect("index fits") + i],
                "source byte"
            );
        }
    } else {
        assert!(slice.is_none(), "no bytes outside source");
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn span_bytes_borrow_exactly_the_valid_slice() {
    let data: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= data.len());
    check_slice(&data[..len], kani::any(), kani::any());
}

#[test]
fn missing_invalid_and_empty_spans() {
    check_interval(u32::MAX, 0, 1, 2, 1);
    check_interval(2, 1, u32::MAX, 0, 2);
    check_interval(0, 1, u32::MAX, 0, 1);
    check_interval(2, 3, 0, 1, 3);
    check_interval(0, 1, 1, 2, 2);
    check_match(usize::from(Half::from(u32::MAX)), 0, 0);
    check_match(usize::from(Half::from(u32::MAX)), 0, 1);
    check_match(usize::MAX, 1, 2);
    for (start, end) in [(u32::MAX, 0), (0, 0), (2, 2), (1, 2), (2, 1), (0, 3)] {
        check_slice(&[1, 2], start, end);
    }
}
