load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"], qualified_name = ["logging.debug", "logging.info", "logging.warning", "logging.warn", "logging.error", "logging.critical", "logging.fatal", "logging.exception"])
    s = child("constant")
    last = child(not_("keyword"))
    return select.ast("call").has(f, child("call-arguments").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), last.no(before(not_("keyword"))).last()).no(child("starred"), child("keyword"))).has(s.field_index.is_(0), last.field_index.is_(ge(1)), s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%|%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$"), last.field_index.is_(lt(((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*"))))).emit(f)

def arm1():
    f = field("func", ["name", "attribute"], qualified_name = "logging.log")
    s = child("constant")
    last = child(not_("keyword"))
    return select.ast("call").has(f, child("call-arguments").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), last.no(before(not_("keyword"))).last()).no(child("starred"), child("keyword"))).has(s.field_index.is_(1), last.field_index.is_(ge(2)), s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%|%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$"), (last.field_index - 1).is_(lt(((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*"))))).emit(f)

def arm2(branch):
    f = field("func", "attribute")
    recv = field("value", "name")
    s = child("constant")
    last = child(not_("keyword"))
    base = select.ast("call").has(f.has(recv.first(), field("attr", "identifier", text = ["debug", "info", "warning", "warn", "error", "critical", "fatal", "exception"])), child("call-arguments").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), last.no(before(not_("keyword"))).last()).no(child("starred"), child("keyword"))).has(recv.static_name.matches(r"(?:(?i)^log|_logger$)"), s.field_index.is_(0), last.field_index.is_(ge(1)), s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%|%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$"), last.field_index.is_(lt(((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*")))))
    if branch == 0:
        return base.has(recv.binding_state.is_("unbound")).emit(f)
    else:
        return base.has(recv.binding_kind.is_(not_("import"))).emit(f)

def arm3(branch):
    f = field("func", "attribute")
    base = field("value", "name")
    s = child("constant")
    last = child(not_("keyword"))
    base_1 = select.ast("call").has(f.has(field("value", "attribute").has(base.first(), field("attr", "identifier", text = ["logger", "log"])).first(), field("attr", "identifier", text = ["debug", "info", "warning", "warn", "error", "critical", "fatal", "exception"])), child("call-arguments").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), last.no(before(not_("keyword"))).last()).no(child("starred"), child("keyword"))).has(s.field_index.is_(0), last.field_index.is_(ge(1)), s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%|%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$"), last.field_index.is_(lt(((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*")))))
    if branch == 0:
        return base_1.has(base.binding_state.is_("unbound")).emit(f)
    else:
        return base_1.has(base.binding_kind.is_(not_("import"))).emit(f)

def arm4():
    f = field("func", "attribute")
    s = child("constant")
    last = child(not_("keyword"))
    return select.ast("call").has(f.has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = "logging.getLogger")).first(), field("attr", "identifier", text = ["debug", "info", "warning", "warn", "error", "critical", "fatal", "exception"])), child("call-arguments").has(s.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))), last.no(before(not_("keyword"))).last()).no(child("starred"), child("keyword"))).has(s.field_index.is_(0), last.field_index.is_(ge(1)), s.string_decoded.matches(not_(r"%\([^)]*\)")), s.string_decoded.matches(r"^(?:[^%]|%%|%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*$"), last.field_index.is_(lt(((count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa]") + count_matches(s.string_decoded, r"%[#0 +\x2d]*\*")) + count_matches(s.string_decoded, r"%[#0 +\x2d]*(?:\*|[0-9]+)?\.\*"))))).emit(f)

QUERY = query(
    [arm0(), arm1()] + [arm2(branch) for branch in range(2)] + [arm3(branch) for branch in range(2)] + [arm4()],
    suppress = suppress(["PLE1206"]),
)
