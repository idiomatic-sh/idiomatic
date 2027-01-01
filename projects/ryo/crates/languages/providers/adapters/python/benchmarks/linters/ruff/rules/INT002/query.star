load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    m = field("func", "attribute")
    f = field("func", "name")
    return select.ast("call").has(m, parent("call-arguments").has(parent("call").has(f))).no(after()).has(m.static_name.is_("format"), f.static_name.is_(["_", "gettext", "ngettext"]))

def arm1():
    m = field("func", "attribute")
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(m, parent("call-arguments").has(parent("call").has(f))).no(after()).has(m.static_name.is_("format"), f.qualified_name.is_(["gettext.gettext", "gettext.ngettext", "builtins._", "builtins.gettext", "builtins.ngettext"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["INT002"]),
)
