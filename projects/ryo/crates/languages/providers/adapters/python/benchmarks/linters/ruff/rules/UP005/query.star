load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("func", "attribute")
    s = field("value", "name")
    return select.ast("call").has(a.has(s)).has(s.static_name.is_("self"), a.static_name.is_(["assertAlmostEquals", "assertEquals", "assertNotAlmostEquals", "assertNotEquals", "assertNotRegexpMatches", "assertRaisesRegexp", "assertRegexpMatches", "assert_", "failIf", "failIfAlmostEqual", "failIfEqual", "failUnless", "failUnlessAlmostEqual", "failUnlessEqual", "failUnlessRaises"])).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["UP005", "U005"]),
)
