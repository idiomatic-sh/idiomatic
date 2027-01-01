load("python/ruff/noqa-directives.star", "suppress")

TC_GUARDS = ["typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"]
NOT_PYI = not_(r"\.pyi$")
SCOPE_OUT = ["function-def", "async-function-def", "class-def"]

def future_ann():
    return field("body", "import-from").has(
        field("module", "identifier", text = "__future__"),
        field("names", "alias").has(field("name", "identifier", text = "annotations")),
    ).first()

def tc_if_in_module(extra_mod = None):
    m = parent("module") if extra_mod == None else parent("module").has(extra_mod)
    return parent("if").has(m, field("test", ["name", "attribute"], qualified_name = TC_GUARDS).first())

def arm0(branch):
    guard = select.glob("**", path_matches = NOT_PYI).ast("if")
    a = declaration("alias")
    r = contains("name", binding_kind = "import", binding_access = "read").has(
        a.no(field("asname", "identifier")).has(
            parent(["import", "import-from"]).no(parent("module")).has(
                ancestor("if", outside = SCOPE_OUT, start = guard.start),
            ),
        ),
    ).no(
        ancestor(["type-alias", "constant"]),
        ancestor("type-params"),
    )
    cond = r.start.is_(lt(guard.start)) if branch == 0 else r.start.is_(ge(guard.end))
    return guard.has(
        field("test", ["name", "attribute"], qualified_name = TC_GUARDS).first(),
        contains(["import", "import-from"], outside = SCOPE_OUT).has(field("names", "alias").no(field("asname", "identifier"))).first(),
        parent("module").has(r),
    ).has(cond).emit(a)

def arm1(branch):
    guard = select.glob("**", path_matches = NOT_PYI).ast("if")
    an = field("asname", "identifier")
    a = declaration("alias")
    r = contains("name", binding_kind = "import", binding_access = "read").has(
        a.has(
            an,
            parent(["import", "import-from"]).has(parent("if", start = guard.start)),
        ),
    ).no(
        ancestor(["type-alias", "constant"]),
        ancestor("type-params"),
    )
    cond = r.start.is_(lt(guard.start)) if branch == 0 else r.start.is_(ge(guard.end))
    return guard.has(
        field("test", ["name", "attribute"], qualified_name = TC_GUARDS).first(),
        field("body", ["import", "import-from"]).has(field("names", "alias").has(field("asname", "identifier"))).first(),
        parent("module").has(r),
    ).has(cond).emit(an)

def arm2():
    a = field("names", "alias")
    an = field("name", "identifier")
    return select.glob("**", path_matches = NOT_PYI).ast("if").has(
        field("test", ["name", "attribute"], qualified_name = TC_GUARDS).first(),
        field("body", ["import", "import-from"]).has(a.has(an).no(field("asname", "identifier"))),
        parent("module").has(
            field("body", ["assign", "aug-assign"]).has(
                field("targets", "name", static_name = "__all__"),
                field("value", ["list", "tuple", "set"]).has(child("constant", string_decoded = an.text).has(child("string-part"))).first(),
            ).first(),
        ).no(field("body", "function-def").has(field("name", "identifier", text = "__getattr__"))),
    ).emit(a)

def arm3():
    an = field("asname", "identifier")
    return select.glob("**", path_matches = NOT_PYI).ast("if").has(
        field("test", ["name", "attribute"], qualified_name = TC_GUARDS).first(),
        field("body", ["import", "import-from"]).has(field("names", "alias").has(an)),
        parent("module").has(
            field("body", ["assign", "aug-assign"]).has(
                field("targets", "name", static_name = "__all__"),
                field("value", ["list", "tuple", "set"]).has(child("constant", string_decoded = an.text).has(child("string-part"))).first(),
            ).first(),
        ).no(field("body", "function-def").has(field("name", "identifier", text = "__getattr__"))),
    ).emit(an)

def arm4():
    a = declaration("alias")
    return select.ast(["function-def", "async-function-def"]).has(
        field("body", "ann-assign").has(
            field("annotation", "name", binding_reads = 1).has(
                a.no(field("asname", "identifier")).has(parent(["import", "import-from"]).has(tc_if_in_module())),
            ),
        ),
    ).emit(a)

def unless_future_ann_use(owner, fld):
    a = declaration("alias")
    f_node = field(fld)
    r = contains("name", binding_kind = "import", binding_reads = 1).has(
        ancestor(owner).has(f_node),
        a.no(field("asname", "identifier")).has(parent(["import", "import-from"]).has(parent("if"))),
    )
    return select.ast("if").has(
        field("test", ["name", "attribute"], qualified_name = TC_GUARDS).first(),
        parent("module").has(
            future_ann(),
            r,
        ),
    ).has(r.start.is_(ge(f_node.start)), r.end.is_(le(f_node.end))).emit(a)

def arm11():
    an = field("name", "identifier")
    a = field("names", "alias").has(an).no(field("asname", "identifier"))
    return select.ast("if").has(
        field("test", ["name", "attribute"], qualified_name = TC_GUARDS).first(),
        parent("module"),
        field("body", ["import", "import-from"]).has(a),
        field("orelse", "elif-else-clause").has(field("body", "assign").has(field("targets", "name", static_name = an.text)).first()).first(),
    ).emit(a)

def arm12():
    a = field("names", "alias")
    an = field("name", "identifier")
    return select.ast("if").has(
        field("test", ["name", "attribute"], qualified_name = TC_GUARDS).first(),
        field("body", ["import", "import-from"]).has(a.has(an).no(field("asname", "identifier"))),
        parent("module").has(
            field("body", ["class-def", "function-def", "async-function-def"]).has(field("name", "identifier", text = an.text)).first(),
        ),
    ).emit(a)

def arm13():
    a = field("names", "alias")
    an = field("name", "identifier")
    return select.ast("if").has(
        field("test", ["name", "attribute"], qualified_name = TC_GUARDS).first(),
        field("body", ["import", "import-from"]).has(a.has(an).no(field("asname", "identifier"))),
        parent("module").has(
            field("body", "assign").has(field("targets", "name", text = an.text)).first(),
        ),
    ).emit(a)

QUERY = query(
    [arm0(0), arm0(1), arm1(0), arm1(1), arm2(), arm3()],
    unless = [
        arm4(),
        unless_future_ann_use("ann-assign", "annotation"),
        unless_future_ann_use("arg", "annotation"),
        unless_future_ann_use(["function-def", "async-function-def"], "returns"),
        arm11(),
        arm12(),
        arm13(),
    ],
    suppress = suppress(["TC004"]),
)
