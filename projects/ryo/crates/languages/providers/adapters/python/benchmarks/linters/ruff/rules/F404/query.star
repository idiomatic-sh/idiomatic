load("python/ruff/noqa-directives.star", "suppress")

def future_imp():
    return field("body", "import-from").has(field("module", "identifier", static_name = "__future__"))

def arm0():
    first_s = field("body").first()
    imp = future_imp()
    return select.ast("module").has(
        first_s,
        imp,
        field("body", not_("import-from"), start = gt(first_s.start), end = lt(imp.start)).first(),
    ).emit(imp)

def arm_after_non_future():
    imp = future_imp()
    return select.ast("module").has(
        imp,
        field("body", "import-from", end = lt(imp.start)).no(field("module", "identifier", static_name = "__future__")).first(),
    ).emit(imp)

def arm1():
    first_s = field("body", not_(["expr", "import-from"])).first()
    imp = future_imp()
    return select.ast("module").has(first_s, imp).has(first_s.field_index.is_(0), first_s.start.is_(lt(imp.start))).emit(imp)

def arm2():
    first_s = field("body", "expr").no(field("value", "constant").has(child("string-part"))).first()
    imp = future_imp()
    return select.ast("module").has(first_s, imp).has(first_s.field_index.is_(0), first_s.start.is_(lt(imp.start))).emit(imp)

QUERY = query(
    [
        select.ast("import-from").has(field("module", "identifier", static_name = "__future__")).no(parent("module")),
        arm0(),
        arm_after_non_future(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["F404"]),
)
