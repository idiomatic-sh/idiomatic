load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    r = select.ast("file-redirect")
    return r.has(parent("redirected-statement").has(parent("command-substitution"))).no(field("descriptor")).has(r.static_name.is_([">", ">>", ">|", "&>", "&>>"]))

def arm1():
    r = select.ast("file-redirect")
    return r.has(parent("redirected-statement").has(parent("command-substitution")), field("descriptor", "file-descriptor", static_name = "1")).has(r.static_name.is_([">", ">>", ">|"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2328"]),
)
