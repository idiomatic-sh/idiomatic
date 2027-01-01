load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    kw = select.ast("keyword")
    v = field("value", "constant")
    f = field("func", ["name", "attribute"])
    base = kw.has(field("arg", "identifier"), v.first(), parent("call-arguments").has(parent("call").has(f))).no(ancestor("except-handler")).has(kw.static_name.is_("exc_info"), f.qualified_name.is_(["logging.debug", "logging.info", "logging.warn", "logging.warning", "logging.error", "logging.critical", "logging.exception"]))
    if branch == 0:
        return base.has(v.text.is_("True"))
    elif branch == 1:
        return base.has(v.text.is_("..."))
    elif branch == 2:
        return base.has(v.numeric_value.is_(not_(0)))
    elif branch == 3:
        return base.has(v.numeric_float.is_(1), v.numeric_digits.matches(r"[1-9]"))
    elif branch == 4:
        return base.has(v.numeric_digits.matches(r"[1-9]"), v.numeric_digits.matches(r"[jJ]$"))
    else:
        return base.has(v.string_decoded.is_(not_("")))

def arm1(branch):
    kw = select.ast("keyword")
    v = field("value", "constant")
    f = field("func", "name")
    base = kw.has(field("arg", "identifier"), v.first(), parent("call-arguments").has(parent("call").has(f))).no(ancestor("except-handler")).has(kw.static_name.is_("exc_info"), f.qualified_name.is_("logging.log"))
    if branch == 0:
        return base.has(v.text.is_("True"))
    elif branch == 1:
        return base.has(v.text.is_("..."))
    elif branch == 2:
        return base.has(v.numeric_value.is_(not_(0)))
    elif branch == 3:
        return base.has(v.numeric_float.is_(1), v.numeric_digits.matches(r"[1-9]"))
    elif branch == 4:
        return base.has(v.numeric_digits.matches(r"[1-9]"), v.numeric_digits.matches(r"[jJ]$"))
    else:
        return base.has(v.string_decoded.is_(not_("")))

def arm2(branch):
    kw = select.ast("keyword")
    v = field("value", "constant")
    a = field("func", "attribute")
    b = field("value", ["name", "attribute"])
    base = kw.has(field("arg", "identifier"), v.first(), parent("call-arguments").has(parent("call").has(a.has(b.first())))).no(ancestor("except-handler")).has(kw.static_name.is_("exc_info"), a.static_name.is_(["debug", "info", "warn", "warning", "error", "critical", "exception"]))
    if branch == 0:
        return base.has(b.qualified_name.is_(["logging", "flask.current_app.logger"]), v.text.is_("True"))
    elif branch == 1:
        return base.has(b.qualified_name.is_(["logging", "flask.current_app.logger"]), v.text.is_("..."))
    elif branch == 2:
        return base.has(b.qualified_name.is_(["logging", "flask.current_app.logger"]), v.numeric_value.is_(not_(0)))
    elif branch == 3:
        return base.has(b.qualified_name.is_(["logging", "flask.current_app.logger"]), v.numeric_float.is_(1), v.numeric_digits.matches(r"[1-9]"))
    elif branch == 4:
        return base.has(b.qualified_name.is_(["logging", "flask.current_app.logger"]), v.numeric_digits.matches(r"[1-9]"), v.numeric_digits.matches(r"[jJ]$"))
    elif branch == 5:
        return base.has(b.qualified_name.is_(["logging", "flask.current_app.logger"]), v.string_decoded.is_(not_("")))
    elif branch == 6:
        return base.has(b.static_name.matches(r"^(?:log.*|.*logger|.*logging|LOG.*|.*LOGGER|.*LOGGING)$"), v.text.is_("True"))
    elif branch == 7:
        return base.has(b.static_name.matches(r"^(?:log.*|.*logger|.*logging|LOG.*|.*LOGGER|.*LOGGING)$"), v.text.is_("..."))
    elif branch == 8:
        return base.has(b.static_name.matches(r"^(?:log.*|.*logger|.*logging|LOG.*|.*LOGGER|.*LOGGING)$"), v.numeric_value.is_(not_(0)))
    elif branch == 9:
        return base.has(b.static_name.matches(r"^(?:log.*|.*logger|.*logging|LOG.*|.*LOGGER|.*LOGGING)$"), v.numeric_float.is_(1), v.numeric_digits.matches(r"[1-9]"))
    elif branch == 10:
        return base.has(b.static_name.matches(r"^(?:log.*|.*logger|.*logging|LOG.*|.*LOGGER|.*LOGGING)$"), v.numeric_digits.matches(r"[1-9]"), v.numeric_digits.matches(r"[jJ]$"))
    else:
        return base.has(b.static_name.matches(r"^(?:log.*|.*logger|.*logging|LOG.*|.*LOGGER|.*LOGGING)$"), v.string_decoded.is_(not_("")))

def arm3(branch):
    kw = select.ast("keyword")
    v = field("value", "constant")
    a = field("func", "attribute")
    cf = field("func", ["name", "attribute"])
    base = kw.has(field("arg", "identifier"), v.first(), parent("call-arguments").has(parent("call").has(a.has(field("value", "call").has(cf).first())))).no(ancestor("except-handler")).has(kw.static_name.is_("exc_info"), a.static_name.is_(["debug", "info", "warn", "warning", "error", "critical", "exception"]), cf.qualified_name.is_(["logging.getLogger", "logging.Logger"]))
    if branch == 0:
        return base.has(v.text.is_("True"))
    elif branch == 1:
        return base.has(v.text.is_("..."))
    elif branch == 2:
        return base.has(v.numeric_value.is_(not_(0)))
    elif branch == 3:
        return base.has(v.numeric_float.is_(1), v.numeric_digits.matches(r"[1-9]"))
    elif branch == 4:
        return base.has(v.numeric_digits.matches(r"[1-9]"), v.numeric_digits.matches(r"[jJ]$"))
    else:
        return base.has(v.string_decoded.is_(not_("")))

QUERY = query(
    [arm0(branch) for branch in range(6)] + [arm1(branch) for branch in range(6)] + [arm2(branch) for branch in range(12)] + [arm3(branch) for branch in range(6)],
    suppress = suppress(["LOG014"]),
)
