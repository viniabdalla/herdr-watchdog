"""What each harness shows in its composer, read in one place (spec #66, story 39)."""
import re


def is_rule(row):
    """A horizontal box rule (the line Claude draws under its composer)."""
    chars = [c[0] for c in row if not c[0].isspace()]
    return len(chars) >= 3 and all(ch in '─━' for ch in chars)


def read(screen):
    """Rows of the visible composer and whether the layout is one we know how to close.

    Dim placeholder text is not a draft.

    Inspect styled cells, not a search for the prompt text in scrollback. Wrapped
    composer rows share its background. Unknown layouts fail closed.
    """
    rows = []
    dim = False
    background = None
    for line in screen.splitlines():
        cells = []
        for part in re.split(r'(\x1b\[[0-9;]*m)', line):
            if part.startswith('\x1b['):
                codes = [int(x or '0') for x in part[2:-1].split(';')]
                i = 0
                while i < len(codes):
                    code = codes[i]
                    if code == 0: dim, background = False, None
                    elif code == 2: dim = True
                    elif code == 22: dim = False
                    elif code == 49: background = None
                    elif code == 48 and i+1 < len(codes):
                        end = i+5 if codes[i+1] == 2 else i+3
                        background = tuple(codes[i:end]); i = end-1
                    elif 40 <= code <= 47 or 100 <= code <= 107: background = (code,)
                    elif code == 38 and i+1 < len(codes):
                        i += 4 if codes[i+1] == 2 else 2
                    i += 1
            else:
                cells.extend((char, dim, background) for char in part)
        rows.append(cells)
    candidates = [(n, i) for n, row in enumerate(rows) for i, cell in enumerate(row)
                  if cell[0] in ('›', '❯') and all(c[0].isspace() for c in row[:i])]
    if not candidates:
        return None, False
    n, i = candidates[-1]
    bg = rows[n][i][2]
    if bg is not None:
        start = n
        while start > 0 and any(c[2] == bg for c in rows[start-1]):
            start -= 1
        n, i = next((row, col) for row, col in candidates if start <= row <= n)
    content = [rows[n][i+1:]]
    closed = bg is not None
    if bg is None:
        # Claude draws no composer background: continuation rows repeat the gutter
        # and a rule row closes the box. Without that closing rule (a pane too short
        # to show it, or an unknown layout) only the marker row is read: fail closed.
        rule = next((k for k in range(n+1, len(rows)) if is_rule(rows[k])), None)
        margin = i+2
        if rule is not None and all(all(c[0].isspace() for c in row[:margin]) for row in rows[n+1:rule]):
            closed = True
            content += [row[margin:] for row in rows[n+1:rule]]
            while len(content) > 1 and not any(c[0].strip() for c in content[-1]):
                content.pop()
        rows = []
    for row in rows[n+1:]:
        if not any(c[0].strip() for c in row):
            if bg is None: break
            continue
        if bg is None or any(c[0].strip() and c[2] != bg for c in row):
            break
        margin = i+2  # marker plus its separator; continuation rows repeat this gutter
        if len(row) >= margin and all(c[0].isspace() for c in row[:margin]):
            row = row[margin:]
        content.append(row)
    if all(not char.strip() or dim for row in content for char, dim, _ in row):
        return [], closed
    text = [''.join(c[0] for c in row).rstrip() for row in content]
    if text and text[0][:1] in (' ', '\xa0'): text[0] = text[0][1:]
    return text, closed


def composer(screen):
    """Rows of the composer (`[]` empty, `None` unknown layout); the Religar still compares them."""
    return read(screen)[0]


def state(screen):
    """The one question the delivery asks of a composer: `empty`, `busy` or `unknown`.

    Spec #66 (Implementation Decisions): `unknown` counts as busy before pasting. A screen is unknown when
    no prompt marker is visible, or Claude's composer is not closed by its rule (a permission dialog, a
    trust screen, a pane too short to show it). Read the screen as ANSI: only SGR 2 (dim) tells the hint
    Claude and Codex show in an empty composer from a draft (docs/composer-captures.md)."""
    rows, closed = read(screen)
    if rows is None or not closed:
        return 'unknown'
    return 'empty' if rows == [] else 'busy'



def matches(rows, text):
    if not rows: return False
    # Soft wraps can elide a word separator or split a word; hard breaks
    # preserve a newline. The TUI gutter has already been removed by composer().
    return re.fullmatch(r'(?:\n| |)'.join(re.escape(row) for row in rows), text) is not None
