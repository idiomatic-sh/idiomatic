load("python/ruff/noqa-directives.star", "suppress")

PCT_BAD_RE = r"^(?:[^%]|%%|%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[diouxXeEfFgGcrsa])*%(?:\([^)]*\))?[#0 +\x2d]*(?:\*|[0-9]+)?(?:\.(?:\*|[0-9]+))?[hlL]?[^%#0 +\x2d*0-9.hlLdiouxXeEfFgGcrsa(]"
LOG_QNS = ["logging.debug", "logging.info", "logging.warning", "logging.warn", "logging.error", "logging.critical", "logging.fatal", "logging.exception", "logging.log"]
FMT_BAD_1 = r"\{[^{}:]*:(?:[^{}][<>=^]|[<>=^])[+\x2d ]?#?0?[\p{Nd}]*[_,]?(?:\.[\p{Nd}]+)?[^bcdeEfFgGnosxX%0-9.<>=^+\x2d #_,{}\p{Nd}][^{}]*\}"
FMT_BAD_2 = r"\{[^{}:]*:[+\x2d ]?#?0?[\p{Nd}]*[_,]?(?:\.[\p{Nd}]+)?[^bcdeEfFgGnosxX%0-9.<>=^+\x2d #_,{}\p{Nd}](?:[^<>=^}][^{}]*)?\}"
FMT_BAD_DBL = r"\{[^{}:]*:(?:(?:[^{}][<>=^]|[<>=^])[+\x2d ]?#?0?[\p{Nd}]*[_,]?(?:\.[\p{Nd}]+)?[^bcdeEfFgGnosxX%0-9.<>=^+\x2d #_,{}\p{Nd}][^{}]*|[+\x2d ]?#?0?[\p{Nd}]*[_,]?(?:\.[\p{Nd}]+)?[^bcdeEfFgGnosxX%0-9.<>=^+\x2d #_,{}\p{Nd}](?:[^<>=^}][^{}]*)?)\}.*\{[^{}:]*:(?:(?:[^{}][<>=^]|[<>=^])[+\x2d ]?#?0?[\p{Nd}]*[_,]?(?:\.[\p{Nd}]+)?[^bcdeEfFgGnosxX%0-9.<>=^+\x2d #_,{}\p{Nd}][^{}]*|[+\x2d ]?#?0?[\p{Nd}]*[_,]?(?:\.[\p{Nd}]+)?[^bcdeEfFgGnosxX%0-9.<>=^+\x2d #_,{}\p{Nd}](?:[^<>=^}][^{}]*)?)\}"

def custom_format_class():
    return declaration("class-def").has(field("body", "function-def").has(field("name", "identifier", text = "__format__")))

def arm0():
    s = field("left", "constant")
    return select.ast("bin-op", tag = "percent").has(s.has(child("string-part"))).has(s.string_decoded.matches(PCT_BAD_RE))

def arm1():
    s = child("constant")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = LOG_QNS),
        child("call-arguments").has(s.has(child("string-part"))),
    ).has(s.field_index.is_(0), s.string_decoded.matches(PCT_BAD_RE))

def arm2(branch):
    s = field("value", "constant")
    base = select.ast("call").has(field("func", "attribute").has(s.has(child("string-part")).first(), field("attr", "identifier", text = "format")))
    return base.has(s.string_decoded.matches(FMT_BAD_1 if branch == 0 else FMT_BAD_2))

def arm3():
    s = field("value", "constant")
    return select.ast("call").has(field("func", "attribute").has(s.has(child("string-part")).first(), field("attr", "identifier", text = "format"))).has(s.string_decoded.matches(FMT_BAD_DBL)).keyed(s)

def arm4():
    s = field("value", "constant")
    arg_call = child("call")
    return select.ast("call").has(
        field("func", "attribute").has(s.has(child(["string-part", "bytes-part"])).first(), field("attr", "identifier", text = "format")),
        child("call-arguments").has(arg_call.has(field("func", "name").has(custom_format_class()))),
    ).has(
        arg_call.field_index.is_(0),
        s.string_decoded.matches(r"\{(?:0)?:"),
        s.string_decoded.matches(not_(r"\{(?:0)?![sra]:")),
        s.string_decoded.matches(not_(r"\{(?:0)?(?:\.|\[)[^{}:!]*:")),
    )

def arm5():
    s = field("value", "constant")
    return select.ast("call").has(
        field("func", "attribute").has(s.has(child(["string-part", "bytes-part"])).first(), field("attr", "identifier", text = "format")),
        child("call-arguments").has(child("keyword").has(field("value", "call").has(field("func", "name").has(custom_format_class())).first())).count(child(), 1),
    ).has(
        s.string_decoded.matches(not_(r"\{[^{}:!]*![sra]:")),
        s.string_decoded.matches(not_(r"\{[^{}:!\[]*(?:\.|\[)[^{}:!]*:")),
    )

def arm6():
    s = field("value", "constant")
    arg_var = child("name")
    return select.ast("call").has(
        field("func", "attribute").has(s.has(child(["string-part", "bytes-part"])).first(), field("attr", "identifier", text = "format")),
        child("call-arguments").has(
            arg_var.has(declaration("name").has(parent("assign").has(field("value", "call").has(field("func", "name").has(custom_format_class())).first()))).no(before(not_("keyword"))),
        ),
    ).has(
        arg_var.binding_writes.is_(0),
        arg_var.field_index.is_(0),
        s.string_decoded.matches(not_(r"\{[^{}:!]*![sra]:")),
        s.string_decoded.matches(not_(r"\{[^{}:!\[]*(?:\.|\[)[^{}:!]*:")),
    )

QUERY = query(
    [arm0(), arm1(), arm2(0), arm2(1), arm3()],
    unless = [arm4(), arm5(), arm6()],
    suppress = suppress(["PLE1300"]),
)
