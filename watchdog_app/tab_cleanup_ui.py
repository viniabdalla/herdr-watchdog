"""Interactive tab cleanup panel.

Click [ FECHAR ] on a tab: if that tab is selected, every selected tab is offered;
otherwise only the clicked one. Nothing closes before the confirmation dialog.
"""
import curses
import unicodedata

from . import tab_cleanup as core
from .accounts import printable_text

STATUS = {'working': ('green', '●'), 'blocked': ('red', '▲'), 'done': ('cyan', '✓'),
          'idle': ('yellow', '○'), 'unknown': ('dim', '·')}
BADGE = {core.CLOSE: 'b_close', core.REVIEW: 'b_review', core.KEEP: 'b_keep'}


def width(value):
    return sum(2 if unicodedata.east_asian_width(c) in 'WF' else 1 for c in value)


def fit(value, n):
    value = printable_text(value or '')
    while width(value) > n:
        value = value[:-1]
    return value + ' ' * (n - width(value))


def palette():
    attrs = {k: curses.A_BOLD if k.startswith('b_') else 0 for k in
             ('green', 'red', 'cyan', 'yellow', 'magenta', 'b_close', 'b_review', 'b_keep', 'title')}
    attrs['dim'] = curses.A_DIM
    try:
        if curses.has_colors():
            curses.start_color()
            try:
                curses.use_default_colors();bg = -1
            except curses.error:
                bg = curses.COLOR_BLACK
            pairs = [('green', curses.COLOR_GREEN, bg, 0), ('red', curses.COLOR_RED, bg, 0),
                     ('cyan', curses.COLOR_CYAN, bg, 0), ('yellow', curses.COLOR_YELLOW, bg, 0),
                     ('magenta', curses.COLOR_MAGENTA, bg, curses.A_BOLD),
                     ('b_close', curses.COLOR_WHITE, curses.COLOR_RED, curses.A_BOLD),
                     ('b_review', curses.COLOR_BLACK, curses.COLOR_YELLOW, curses.A_BOLD),
                     ('b_keep', curses.COLOR_WHITE, curses.COLOR_GREEN, curses.A_BOLD),
                     ('title', curses.COLOR_WHITE, curses.COLOR_BLUE, curses.A_BOLD)]
            for n, (name, fg, back, extra) in enumerate(pairs, 1):
                curses.init_pair(n, fg, back)
                attrs[name] = curses.color_pair(n) | extra
    except curses.error:
        pass
    return attrs


class CleanupUI:
    def __init__(self, screen, workspace, *, attrs=None, plan=None, apply=None):
        self.screen, self.ws = screen, workspace
        self.attrs = attrs if attrs is not None else palette()
        self._plan, self._apply = plan or core.build_plan, apply or core.apply
        self.selected, self.pending, self.mode = set(), [], 'list'
        self.scroll, self.cursor, self.notice = 0, 0, ''
        self.targets, self.armed = [], None
        self.reload()

    # data -----------------------------------------------------------------
    def reload(self):
        self.plan = self._plan(self.ws)
        live = {t['tab'] for t in self.plan['tabs'] if t['action'] == core.CLOSE}
        self.selected &= live
        self.closable = [t['tab'] for t in self.plan['tabs'] if t['action'] == core.CLOSE]
        self.cursor = min(self.cursor, max(0, len(self.closable) - 1))

    def tab(self, tab_id):
        return next(t for t in self.plan['tabs'] if t['tab'] == tab_id)

    # actions --------------------------------------------------------------
    def click_close(self, tab_id):
        """Selected tab -> offer the whole selection; otherwise only the clicked tab."""
        self.pending = [t for t in self.closable if t in self.selected] if tab_id in self.selected else [tab_id]
        self.mode = 'confirm'

    def confirm(self):
        closed, skipped, log = self._apply(self.ws, self.pending)
        self.selected -= {t for t, _ in closed}
        parts = [f'{len(closed)} fechada(s)'] + [f'{t} pulada: {why}' for t, why in skipped]
        self.notice = ' · '.join(parts) + f' · log {log}'
        self.pending, self.mode = [], 'list'
        self.reload()

    def handle(self, key):
        if self.mode == 'confirm':
            if key in ('y', 'Y', 's', 'S', 'enter', 'confirm'):
                self.confirm()
            elif key in ('n', 'N', 'escape', 'q', 'cancel'):
                self.pending, self.mode = [], 'list'
            return True
        if key in ('q', 'escape'):
            return False
        if isinstance(key, tuple):
            kind, value = key
            if kind == 'close':
                self.click_close(value)
            elif kind == 'toggle':
                self.selected ^= {value}
                if value in self.closable:
                    self.cursor = self.closable.index(value)
            return True
        here = self.closable[self.cursor] if self.closable else None
        if key in ('j', 'down') and self.closable:
            self.cursor = (self.cursor + 1) % len(self.closable)
        elif key in ('k', 'up') and self.closable:
            self.cursor = (self.cursor - 1) % len(self.closable)
        elif key == ' ' and here:
            self.selected ^= {here}
        elif key == 'enter' and here:
            self.click_close(here)
        elif key == 'a':
            self.selected = set(self.closable) if self.selected != set(self.closable) else set()
        elif key == 'c' and self.selected:
            self.pending, self.mode = [t for t in self.closable if t in self.selected], 'confirm'
        elif key == 'r':
            self.reload();self.notice = 'Atualizado'
        elif key == 'pagedown':
            self.scroll += 10
        elif key == 'pageup':
            self.scroll = max(0, self.scroll - 10)
        return True

    # drawing --------------------------------------------------------------
    def lines(self, cols):
        """Body as lines of (text, attr name, target) segments."""
        a, p = self.attrs, self.plan
        n = {k: sum(1 for t in p['tabs'] if t['action'] == k) for k in (core.CLOSE, core.REVIEW, core.KEEP)}
        out = [[(f" {n[core.CLOSE]} FECHAR ", 'b_close', None), ('  ', None, None),
                (f" {n[core.REVIEW]} REVISAR ", 'b_review', None), ('  ', None, None),
                (f" {n[core.KEEP]} MANTER ", 'b_keep', None),
                (f"   {len(p['tabs'])} tabs · {p['panes']} panes · integração {p['integration']}", 'dim', None)]]
        for t in p['tabs']:
            out.append([])
            act, tab = t['action'], t['tab']
            head = []
            if act == core.CLOSE:
                mark = '[x]' if tab in self.selected else '[ ]'
                cur = tab == (self.closable[self.cursor] if self.closable else None)
                head += [('›' if cur else ' ', 'magenta', None), (mark, 'magenta' if tab in self.selected else None, ('toggle', tab)),
                         (' ', None, None), ('[ FECHAR ]', 'b_close', ('close', tab))]
            else:
                head += [('     ', None, None), (f' {act:<8}', BADGE[act], None)]
            lead = '  ★ líder' if any(r['leader'] for r in t['rows']) else ''
            why = ', '.join(core.REASONS.get(r, r) for r in t['reasons'] if r != 'lider')
            head += [(' ', None, None), (t['label'], 'bold', None), (f'  {tab}', 'dim', None), (lead, 'magenta', None),
                     (f'  · {why}' if why and act != core.CLOSE else '', 'dim', None)]
            out.append(head)
            for r in t['rows']:
                color, icon = STATUS.get(r['status'], STATUS['unknown'])
                row = [('    ', None, None), ('★' if r['leader'] else ' ', 'magenta', None),
                       (f"{icon} {fit(r['status'], 8)}", color, None), (fit(r['pane'], 8), None, None),
                       (fit(r['kind'], 7), None, None)]
                if r['branch']:
                    row += [(fit(r['branch'][-31:], 32), None, None),
                            (fit(r['merge'], 9), 'green' if r['merge'] == 'mesclado' else 'red', None),
                            (f"sujo:{r['dirty']}" if r['dirty'] else 'limpo ', 'red' if r['dirty'] else 'dim', None)]
                else:
                    row += [(fit('—', 47), 'dim', None)]
                row += [('  ' + r['title'], 'dim', None)]
                out.append(row)
        return out

    def put(self, y, x, value, attr, cols):
        if x >= cols - 1:
            return x
        value = fit(value, min(width(printable_text(value)), cols - 1 - x))
        try:
            self.screen.addstr(y, x, value, attr)
        except curses.error:
            pass
        return x + width(value)

    def attr(self, name):
        return curses.A_BOLD if name == 'bold' else self.attrs.get(name, 0) if name else 0

    def draw(self):
        s = self.screen
        rows, cols = s.getmaxyx()
        s.erase();self.targets = []
        self.put(0, 0, fit(f" Watchdog · limpeza de tabs · {self.plan['label']} ({self.ws})", cols - 1), self.attr('title'), cols)
        body = self.lines(cols)
        view = rows - 4
        self.scroll = max(0, min(self.scroll, max(0, len(body) - view)))
        for i, line in enumerate(body[self.scroll:self.scroll + view]):
            x = 0
            for value, name, target in line:
                start = x
                x = self.put(i + 1, x, value, self.attr(name), cols)
                if target:
                    self.targets.append((i + 1, start, x, target))
        foot = rows - 2
        x = 0
        n = len(self.selected)
        for label, key in ((f'[Fechar selecionadas ({n}) c]', 'c'), ('[Selecionar todas a]', 'a'),
                           ('[Atualizar r]', 'r'), ('[Sair q]', 'q')):
            start = x
            x = self.put(foot, x, label, curses.A_REVERSE if key == 'c' and n else 0, cols) + 1
            self.targets.append((foot, start, x - 1, ('key', key)))
        self.put(rows - 1, 0, self.notice or 'Clique em [ FECHAR ] · Espaço/clique em [ ] seleciona · j/k · Enter fecha a tab do cursor',
                 self.attr('dim'), cols)
        if self.mode == 'confirm':
            self.dialog(rows, cols)
        s.refresh()

    def dialog(self, rows, cols):
        items = [self.tab(t) for t in self.pending]
        w = min(cols - 4, max(46, max((width(t['label']) for t in items), default=0) + 12))
        h = min(rows - 2, len(items) + 6)
        y0, x0 = max(0, (rows - h) // 2), max(0, (cols - w) // 2)
        for y in range(h):
            self.put(y0 + y, x0, ' ' * w, curses.A_REVERSE, cols)
        self.put(y0 + 1, x0 + 2, f'Fechar {len(items)} tab(s)?', curses.A_REVERSE | curses.A_BOLD, cols)
        for i, t in enumerate(items[:h - 6]):
            self.put(y0 + 2 + i, x0 + 2, fit(f"• {t['label']}  ({len(t['rows'])} panes)", w - 4), curses.A_REVERSE, cols)
        by = y0 + h - 3
        self.put(by + 1, x0 + 2, 'Worktrees e branches ficam.', curses.A_REVERSE | curses.A_DIM, cols)
        end = self.put(by, x0 + 2, '[ Fechar  y ]', self.attr('b_close'), cols)
        self.targets.append((by, x0 + 2, end, ('key', 'confirm')))
        start = end + 2
        end = self.put(by, start, '[ Cancelar  n ]', curses.A_BOLD, cols)
        self.targets.append((by, start, end, ('key', 'cancel')))

    # input ----------------------------------------------------------------
    def target_at(self, y, x):
        hits = [t for row, left, right, t in self.targets if row == y and left <= x < right]
        return hits[-1] if hits else None  # dialog buttons are appended last

    def mouse(self):
        try:
            _, x, y, _, mask = curses.getmouse()
        except curses.error:
            return None
        if mask & curses.BUTTON4_PRESSED:
            return 'pageup'
        if mask & getattr(curses, 'BUTTON5_PRESSED', 0):
            return 'pagedown'
        target = self.target_at(y, x)
        if mask & curses.BUTTON1_PRESSED:
            self.armed = target
            return None
        clicked = mask & (curses.BUTTON1_CLICKED | curses.BUTTON1_DOUBLE_CLICKED)
        released = mask & curses.BUTTON1_RELEASED and self.armed == target
        self.armed = None
        if not target or not (clicked or released):
            return None
        if self.mode == 'confirm' and target[0] != 'key':
            return None
        return target[1] if target[0] == 'key' else target

    def loop(self):
        try:
            curses.curs_set(0)
        except curses.error:
            pass
        self.screen.keypad(True);self.screen.timeout(-1)
        curses.mouseinterval(150);curses.mousemask(curses.ALL_MOUSE_EVENTS)
        keys = {curses.KEY_UP: 'up', curses.KEY_DOWN: 'down', curses.KEY_NPAGE: 'pagedown',
                curses.KEY_PPAGE: 'pageup', curses.KEY_ENTER: 'enter', '\n': 'enter', '\r': 'enter', '\x1b': 'escape'}
        while True:
            self.draw()
            try:
                raw = self.screen.get_wch()
            except curses.error:
                continue
            key = self.mouse() if raw == curses.KEY_MOUSE else keys.get(raw, raw)
            if key is None:
                continue
            try:
                if not self.handle(key):
                    return
            except Exception as error:  # keep the panel alive; show the reason
                self.notice, self.mode, self.pending = 'Erro: ' + str(error), 'list', []
