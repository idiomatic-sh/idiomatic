"""B4. Report allow/expect attributes in the Rust source files supplied on stdin (NUL-delimited paths)."""
import os
import re
import sys
from pathlib import Path


# Strings (including raw/byte/C strings), chars and comments are opaque to the attribute grammar.
TOKEN = re.compile(r'''//[^\n]*|/\*|(?:br|cr|r)(\#*)"|(?:b|c)?"(?:\\.|[^"\\])*"|b?'(?:\\(?:u\{[^}]*\}|x[0-9a-fA-F]{2}|.)|[^'\\])'|(?:r\#)?[^\W\d]\w*|\s+|.''', re.S)


def tokens(source):
    at = 0
    while at < len(source):
        match = TOKEN.match(source, at)
        word = match.group()
        at = match.end()
        if word == '/*':
            depth = 1
            for delimiter in re.finditer(r'/\*|\*/', source[at:]):
                depth += 1 if delimiter.group() == '/*' else -1
                if depth == 0:
                    at += delimiter.end()
                    break
            else:
                raise ValueError('unterminated block comment')
        elif match[1] is not None:
            end = '"' + match[1]
            at = source.index(end, at) + len(end)
            yield 'literal', match.start()
        elif not (word.isspace() or word.startswith('//')):
            yield word.removeprefix('r#'), match.start()


def forbidden(source):
    stream = list(tokens(source))
    for i, (word, offset) in enumerate(stream):
        if word != '#':
            continue
        start = i + 1
        if stream[start:start + 1] and stream[start][0] == '!':
            start += 1
        if start >= len(stream) or stream[start][0] != '[':
            continue
        # cfg_attr(predicate, attr, ...) can itself contain nested cfg_attr.
        depth = 0
        heads = {0}
        for j in range(start + 1, len(stream)):
            token = stream[j][0]
            if token in (')', ']', '}'):
                if depth == 0:
                    break
                heads.discard(depth)
                heads.discard(~depth)
                depth -= 1
            elif token in ('(', '[', '{'):
                depth += 1
            elif depth in heads:
                if token in ('allow', 'expect'):
                    yield source.count('\n', 0, offset) + 1
                    break
                heads.discard(depth)
                if token == 'cfg_attr':
                    heads.add(~(depth + 1))
            elif token == ',' and ~depth in heads:
                heads.add(depth)


if __name__ == '__main__':
    failed = False
    for entry in sys.stdin.buffer.read().split(b'\0'):
        if entry:
            path = Path(os.fsdecode(entry))
            for line in forbidden(path.read_text()):
                print(f'{path}:{line}: lint suppression')
                failed = True
    sys.exit(failed)
