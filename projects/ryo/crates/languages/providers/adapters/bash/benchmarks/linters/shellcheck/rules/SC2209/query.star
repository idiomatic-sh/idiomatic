load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    w = field("value", "word", static_name = ["ls", "pwd", "date", "uname", "whoami", "id", "cat", "grep", "sed", "awk", "find", "head", "tail", "cut", "sort", "uniq", "wc", "tr", "basename", "dirname", "mktemp", "hostname"])
    return select.ast("variable-assignment").has(w).emit(w)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2209"]),
)
