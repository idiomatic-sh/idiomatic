load("html/html-validate/html-validate-directives.star", "suppress")

def arm0(branch):
    a = select.ast("attribute")
    e = parent("element")
    base = a.has(e).has(a.static_name.is_("role"))
    if branch == 0:
        return base.has(e.static_name.is_("nav"), a.string_decoded.is_("navigation"))
    elif branch == 1:
        return base.has(e.static_name.is_("main"), a.string_decoded.is_("main"))
    elif branch == 2:
        return base.has(e.static_name.is_("button"), a.string_decoded.is_("button"))
    elif branch == 3:
        return base.has(e.static_name.is_("article"), a.string_decoded.is_("article"))
    elif branch == 4:
        return base.has(e.static_name.is_("aside"), a.string_decoded.is_("complementary"))
    elif branch == 5:
        return base.has(e.static_name.is_("dialog"), a.string_decoded.is_("dialog"))
    elif branch == 6:
        return base.has(e.static_name.is_(["ul", "ol"]), a.string_decoded.is_("list"))
    elif branch == 7:
        return base.has(e.static_name.is_("li"), a.string_decoded.is_("listitem"))
    elif branch == 8:
        return base.has(e.static_name.is_("table"), a.string_decoded.is_("table"))
    elif branch == 9:
        return base.has(e.static_name.is_("figure"), a.string_decoded.is_("figure"))
    elif branch == 10:
        return base.has(e.static_name.is_("hr"), a.string_decoded.is_("separator"))
    elif branch == 11:
        return base.has(e.static_name.is_("meter"), a.string_decoded.is_("meter"))
    elif branch == 12:
        return base.has(e.static_name.is_("progress"), a.string_decoded.is_("progressbar"))
    elif branch == 13:
        return base.has(e.static_name.is_("output"), a.string_decoded.is_("status"))
    elif branch == 14:
        return base.has(e.static_name.is_("textarea"), a.string_decoded.is_("textbox"))
    else:
        return base.has(e.static_name.is_(["h1", "h2", "h3", "h4", "h5", "h6"]), a.string_decoded.is_("heading"))

def arm1():
    a = select.ast("attribute")
    return a.has(parent("element", static_name = "a").has(field("attribute", "attribute", static_name = "href"))).has(a.static_name.is_("role"), a.string_decoded.is_("link"))

QUERY = query(
    [arm0(branch) for branch in range(16)] + [arm1()],
    suppress = suppress(["no-redundant-role"]),
)
