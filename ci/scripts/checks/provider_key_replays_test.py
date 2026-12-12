"""Negative coverage cases for production provider key dispatches."""

import unittest
from ci.scripts.checks.provider_key_replays import (
    DispatchedKey,
    dispatched_key,
    verify_complete,
)


class ProviderKeyTests(unittest.TestCase):
    def test_omission_and_substitution_fail(self):
        first = DispatchedKey(2, 1)
        second = DispatchedKey(2, 2)
        verify_complete("item.rs", {"source": first, "target": second})
        for incomplete in ({"source": first}, {"source": first, "target": first}):
            with self.subTest(incomplete=incomplete), self.assertRaises(ValueError):
                verify_complete("item.rs", incomplete)

    def test_only_the_keyed_entry_can_report_its_actual_ordinal(self):
        span = "POINT\tprovider::Item.fill_key\tcalls=1"
        event = (
            "POINT\tprovider::Item.key_dispatch\tcalls=1\tkey_count=2\tkey_ordinal=2"
        )
        summary = "CHECK-SUMMARY\tpassed=8\tfailed=0"
        self.assertEqual(
            dispatched_key("\n".join((span, event, summary))), DispatchedKey(2, 2)
        )
        for lines in (
            (span, summary),
            (span.replace(".fill_key", ".fill"), event, summary),
            (span, event.replace("::Item", "::Neighbor"), summary),
        ):
            with self.subTest(lines=lines), self.assertRaises(ValueError):
                dispatched_key("\n".join(lines))
