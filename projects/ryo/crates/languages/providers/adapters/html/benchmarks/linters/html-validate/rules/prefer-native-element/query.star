load("html/html-validate/html-validate-directives.star", "suppress")

def arm0(branch):
    a = select.ast("attribute")
    e = parent("element")
    base = a.has(e).has(a.static_name.is_("role"))
    if branch == 0:
        return base.has(a.string_decoded.is_("article"), e.static_name.is_(not_("article")))
    elif branch == 1:
        return base.has(a.string_decoded.is_("banner"), e.static_name.is_(not_("header")))
    elif branch == 2:
        return base.has(a.string_decoded.is_("button"), e.static_name.is_(not_(["button", "input"])))
    elif branch == 3:
        return base.has(a.string_decoded.is_("cell"), e.static_name.is_(not_("td")))
    elif branch == 4:
        return base.has(a.string_decoded.is_("checkbox"), e.static_name.is_(not_("input")))
    elif branch == 5:
        return base.has(a.string_decoded.is_("complementary"), e.static_name.is_(not_("aside")))
    elif branch == 6:
        return base.has(a.string_decoded.is_("contentinfo"), e.static_name.is_(not_("footer")))
    elif branch == 7:
        return base.has(a.string_decoded.is_("figure"), e.static_name.is_(not_("figure")))
    elif branch == 8:
        return base.has(a.string_decoded.is_("form"), e.static_name.is_(not_("form")))
    elif branch == 9:
        return base.has(a.string_decoded.is_("heading"), e.static_name.is_(not_(["h1", "h2", "h3", "h4", "h5", "h6"])))
    elif branch == 10:
        return base.has(a.string_decoded.is_("link"), e.static_name.is_(not_("a")))
    elif branch == 11:
        return base.has(a.string_decoded.is_("list"), e.static_name.is_(not_(["ul", "ol", "menu"])))
    elif branch == 12:
        return base.has(a.string_decoded.is_("listbox"), e.static_name.is_(not_("select")))
    elif branch == 13:
        return base.has(a.string_decoded.is_("listitem"), e.static_name.is_(not_("li")))
    elif branch == 14:
        return base.has(a.string_decoded.is_("main"), e.static_name.is_(not_("main")))
    elif branch == 15:
        return base.has(a.string_decoded.is_("navigation"), e.static_name.is_(not_("nav")))
    elif branch == 16:
        return base.has(a.string_decoded.is_("progressbar"), e.static_name.is_(not_("progress")))
    elif branch == 17:
        return base.has(a.string_decoded.is_("radio"), e.static_name.is_(not_("input")))
    elif branch == 18:
        return base.has(a.string_decoded.is_("region"), e.static_name.is_(not_("section")))
    elif branch == 19:
        return base.has(a.string_decoded.is_("table"), e.static_name.is_(not_("table")))
    else:
        return base.has(a.string_decoded.is_("textbox"), e.static_name.is_(not_(["textarea", "input"])))

QUERY = query(
    [arm0(branch) for branch in range(21)],
    suppress = suppress(["prefer-native-element"]),
)
