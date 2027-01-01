load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    r = select.ast("file-redirect")
    dst = field("destination", ["word", "string", "raw-string"])
    arg = field("argument", ["word", "string", "raw-string"])
    return r.has(dst.first(), parent("redirected-statement").has(field("body", "command").has(arg))).has(r.static_name.is_([">", ">>", ">|"]), arg.expression_key.is_(dst.expression_key)).emit(dst)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2094"]),
)
