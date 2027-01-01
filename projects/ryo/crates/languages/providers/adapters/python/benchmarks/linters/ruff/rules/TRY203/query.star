load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    h = field("handlers", "except-handler")
    r = field("body", "raise")
    return select.ast("try").has(h.has(r.no(field("exc"), field("cause")))).has(r.field_index.is_(0)).emit(h)

def arm1():
    h = field("handlers", "except-handler")
    a = field("name", "identifier")
    r = field("body", "raise")
    e = field("exc", "name")
    return select.ast("try").has(h.has(a, r.has(e).no(field("cause")))).has(r.field_index.is_(0), a.static_name.is_(e.static_name)).emit(h)

def unless_try_has_handler(bad_handler, extra_conds = []):
    h = field("handlers", "except-handler")
    base = select.ast("try").has(bad_handler.first(), h)
    if len(extra_conds) > 0:
        base = base.has(*extra_conds)
    return base.emit(h)

def arm2():
    s = field("body", not_("raise"))
    return unless_try_has_handler(field("handlers", "except-handler").has(s.first()), [s.field_index.is_(0)])

def arm3():
    r = field("body", "raise")
    return unless_try_has_handler(field("handlers", "except-handler").has(r.has(field("cause")).first()), [r.field_index.is_(0)])

def arm4():
    r = field("body", "raise")
    return unless_try_has_handler(field("handlers", "except-handler").has(r.has(field("exc")).first()).no(field("name")), [r.field_index.is_(0)])

def arm5():
    r = field("body", "raise")
    return unless_try_has_handler(field("handlers", "except-handler").has(r.has(field("exc", not_("name"))).first()), [r.field_index.is_(0)])

def arm6():
    a = field("name", "identifier")
    r = field("body", "raise")
    e = field("exc", "name")
    return unless_try_has_handler(
        field("handlers", "except-handler").has(a, r.has(e).first()),
        [r.field_index.is_(0), a.static_name.is_(not_(e.static_name))],
    )

QUERY = query(
    [arm0(), arm1()],
    unless = [arm2(), arm3(), arm4(), arm5(), arm6()],
    suppress = suppress(["TRY203", "TRY302"]),
)
