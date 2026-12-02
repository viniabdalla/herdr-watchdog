"""Small VT screen reader for CLI/pty parity (stdlib only)."""
import re


def screen(data, height=30, width=120):
    cells = [[' '] * width for _ in range(height)]
    y = x = 0
    saved = (0, 0)
    top, bottom = 0, height
    text = data.decode(errors='replace')
    tokens = re.finditer(r'\x1b[()][0-9A-Z]|\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07]*(?:\x07|\x1b\\)|\x1b[^\[]|[^\x1b]', text)
    for token in tokens:
        t = token.group()
        if t.startswith('\x1b['):
            code = t[-1]
            raw = t[2:-1]
            if raw.startswith('?'):
                continue
            try:
                args = [int(a or 0) for a in raw.split(';')]
            except ValueError:
                continue
            n = args[0] if args and args[0] else 1
            if code in 'Hf':
                y = (args[0] or 1)-1
                x = (args[1] if len(args)>1 and args[1] else 1)-1
            elif code == 'd': y = n-1
            elif code in 'G`': x = n-1
            elif code == 'A': y -= n
            elif code in 'Be': y += n
            elif code in 'Ca': x += n
            elif code == 'D': x -= n
            elif code == 'E': y += n; x = 0
            elif code == 'F': y -= n; x = 0
            elif code == 'J':
                if args[0] in (2,3): cells = [[' '] * width for _ in range(height)]
                elif args[0] == 0:
                    cells[y][x:] = [' '] * (width-x)
                    for line in range(y+1,height): cells[line] = [' '] * width
                elif args[0] == 1:
                    for line in range(y): cells[line] = [' '] * width
                    cells[y][:x+1] = [' '] * (x+1)
            elif code == 'M': cells[y:] = cells[min(height,y+n):] + [[' '] * width for _ in range(min(n,height-y))]
            elif code == 'L': cells[y:] = [[' '] * width for _ in range(min(n,height-y))] + cells[y:max(y,height-n)]
            elif code == 'r':
                top = (args[0] or 1)-1
                bottom = args[1] if len(args)>1 and args[1] else height
                y = x = 0
            elif code == 'S':
                n = min(n,bottom-top)
                cells[top:bottom] = cells[top+n:bottom] + [[' '] * width for _ in range(n)]
            elif code == 'T':
                n = min(n,bottom-top)
                cells[top:bottom] = [[' '] * width for _ in range(n)] + cells[top:bottom-n]
            elif code == 'K':
                start, end = (0,width) if args[0]==2 else (0,x+1) if args[0]==1 else (x,width)
                cells[y][start:end] = [' '] * (end-start)
            elif code == 'X': cells[y][x:min(width,x+n)] = [' '] * min(n,width-x)
            elif code == 'b':
                previous = cells[y][max(0,x-1)]
                for _ in range(n):
                    if x < width: cells[y][x] = previous; x += 1
            elif code == 's': saved = (y,x)
            elif code == 'u': y,x = saved
            y = max(0,min(height-1,y)); x = max(0,min(width-1,x))
        elif t.startswith('\x1b'):
            continue
        elif t == '\r': x = 0
        elif t == '\n': y = min(height-1,y+1)
        elif t == '\b': x = max(0,x-1)
        elif t == '\t': x = min(width-1,(x//8+1)*8)
        elif t.isprintable():
            if x >= width: x = 0; y = min(height-1,y+1)
            cells[y][x] = t
            x += 1
    return [''.join(row).rstrip() for row in cells]
