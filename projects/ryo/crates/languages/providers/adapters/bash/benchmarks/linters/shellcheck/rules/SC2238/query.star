load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    w = field("destination", "word")
    return select.ast("file-redirect").has(w).has(w.static_name.is_(["awk", "bash", "cat", "chmod", "chown", "cp", "curl", "cut", "dd", "diff", "echo", "egrep", "fgrep", "find", "git", "grep", "gunzip", "gzip", "head", "ln", "ls", "mkdir", "mv", "printf", "rm", "rmdir", "sed", "sh", "sort", "tail", "tar", "tee", "tr", "uniq", "wc", "wget", "xargs"])).emit(w)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2238"]),
)
