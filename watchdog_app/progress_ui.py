"""Live run progress and independent project TODO counts."""
import curses
import signal
from datetime import datetime
from pathlib import Path
import textwrap

from . import long_run
from .mission import RunStore, task_view, run_status, close, FINISHED
from .mission_scope import explain
from .mission_launch import open_run
from .tasks_ui import put, safe
from .todo import SnapshotReader
from .session_progress import Progress
from .actions import Session
from .clean_sessions_ui import Controller
from .progress_agents import Item
import threading


class Refresher(threading.Thread):
    """Spec #21 L43: reading agents takes ~1 s; keys and scrolling never wait for it."""
    def __init__(self, compute, interval=3):
        super().__init__(daemon=True)
        self.compute, self.interval = compute, interval
        self.result, self.error, self.wake = None, None, threading.Event()

    def run(self):
        while True:
            try:
                self.result, self.error = self.compute(), None
            except Exception as error:  # keep the last good screen and show why
                self.error = ('Progress · ' + str(error), 'blocked', None)
            self.wake.wait(self.interval)
            self.wake.clear()

    def latest(self):
        if self.result is None:
            return [self.error] if self.error else None
        return self.result + ([self.error] if self.error else [])

    def now(self):
        self.wake.set()

FOOTER='j/k · clique seleciona · [ir] [fechar] [unblock] · Enter: grupo/execução · x: fechar run · z: zerar grupo · q: sair'
DOTS={'blocked':'alarm','working':'dot_working','queued':'dot_queued','done':'dot_done','idle':'dot_idle'}


def buttons(item, selected):
    """Spec #21 L40-42: [ir] always, [unblock] when blocked or queued, [fechar] only selected and idle."""
    names=[]
    if item.kind=='agent' and item.pane:names.append('ir')
    if item.unblock:names.append('unblock')
    if selected and item.closable and not item.leader:names.append('fechar')
    return names


def draw_item(screen, y, width, item, text, color, palette, attr=0, *, selected=False):
    """Draw one AGENTES line; return the clickable button ranges as (name, x0, x1)."""
    if item.kind=='rule':
        shape,weight={'1':('━',curses.A_BOLD),'2':('─',0),'3':('╌',curses.A_DIM)}.get(item.state,('─',0))
        put(screen,y,shape*max(0,width-2),palette.get('rule',0)|weight)
        return []
    names=buttons(item,selected)
    labels=' '.join('['+name+']' for name in names)
    room=max(4,width-2-(len(labels)+1 if labels else 0))
    red=palette.get('alarm',0) if color=='blocked' else 0
    x=0
    parts=list(item.segments) or [(text,None)]
    if item.kind in ('agent','queue'):
        put(screen,y,'● ',(red or palette.get(DOTS.get(item.state),0))|attr,x);x+=2
    for part,tone in parts:
        if x>=room:break
        part=safe(part)[:room-x]
        put(screen,y,part,(red or palette.get(tone,0))|attr,x);x+=len(part)
    hits=[]
    if labels:
        bx=width-2-len(labels)
        for name in names:
            label='['+name+']'
            put(screen,y,label,(red or curses.A_BOLD)|attr,bx);hits.append((name,bx,bx+len(label)));bx+=len(label)+1
    return hits


def session_rows(view, width=80):
    labels={'ready':('Ready','ready'), 'working':('Working','working'),
            'done':('Done','done'), 'no_checklist':('No checklist','unavailable'),
            'catching_up':('Catching up','review'), 'unsupported':('Unsupported','unavailable'),
            'unavailable':('Unavailable','unavailable')}
    label,color=labels[view.state]
    if view.total is None and view.state!='working':
        return []  # spec #21 L43: no checklist, nothing to show in a short panel
    result=[('SESSION · '+label,color,None)]
    if view.total is not None:
        size=max(4,min(28,width-20))
        filled=size*view.done//view.total
        result.append(('['+'#'*filled+'-'*(size-filled)+f'] {view.done}/{view.total} complete',color,None))
        if view.current:result.append(('Current: '+view.current,color,None))
    elif view.detail:
        result.append((view.detail,color,None))
    result.append(('',None,None))
    return result


def run_rows(repo, store):
    result=[]
    finished=0
    for run in (store or RunStore()).list(repo):
        status=run_status(run)
        if status['finished']:
            finished+=1
            continue  # spec #21 L43: finished runs stay in the store, not on the short panel
        result.append(('RUN '+run['id'][:8]+' · '+status['label'].upper()+' · '+status['detail'],status['color'],run))
        from .mission_single import is_single
        if is_single(run):
            actor = run.get('executor', {}).get('binding') or run.get('participants', {}).get('worker', {}).get('native', {})
            result.append(('Para um agente · Revisão do líder · ' + actor.get('pane', run.get('resources', {}).get('worker', {}).get('pane_id', 'painel indisponível')), None, run))
        if run.get('reason') and run['phase']=='blocked':result.append((run['reason'],'blocked',run))
        if run.get('monitor_problem'):result.append(('Monitor: '+explain(run['monitor_problem']),'blocked',run))
        current={t.get('attempt_id') for t in run['tasks'].values()}|{t.get('gossip_task') for t in run['tasks'].values()}|{run.get('qa_task')}
        for key,message in run.get('report_errors',{}).items():
            if key in current:result.append(('Report needs attention: '+message,'blocked',run))
        for wake in run.get('wakes',{}).values():
            if wake['delivery']!='queued':
                result.append(('Agent notification '+wake['delivery']+' · '+wake['role']+
                    ': inspect the exact conversation queue before retrying. '+wake.get('problem',''),'blocked',run))
        if run.get('transport',{}).get('kind')=='native':
            for delivery in run.get('deliveries',{}).values():
                if delivery['state']=='uncertain':
                    result.append(('Native delivery uncertain · '+delivery['role']+
                        ': inspect the exact thread queue before recovery. '+delivery.get('problem',''),'blocked',run))
        history=0
        for event in (run.get('events') or {}).values():
            if event.get('rejected') or event['delivery']=='history':history+=1;continue
            if event['delivery']!='sent':
                result.append(('Main notification '+event['delivery']+' · '+
                    event.get('notification_problem','Evidence is retained in the run ledger'),
                    'blocked' if event['delivery']=='uncertain' else 'working',run))
        if history:result.append((f'{history} late or superseded report(s) kept in history',None,run))
        for key in run['tasks']:
            task=task_view(run,key)
            result.append((task['label']+' · '+task['title'],task['color'],run))
            stamp=datetime.fromtimestamp(task['updated']).strftime('%m-%d %H:%M:%S')
            result.append((task['agent']+' · '+stamp+' · '+task['summary'],task['color'],run))
        for role,part in run.get('participants',{}).items():
            result.append((role+' · '+part.get('model','Model unavailable')+' · '+
                           part.get('effort','Effort unavailable'),None,run))
            if part.get('problem'):result.append((role+': '+part['problem'],'blocked',run))
        result.append((('Enter: abrir painel do executor · x: fechar execução' if run.get('resources', {}).get('worker') else 'x: fechar execução') if is_single(run) else
                       ('Enter: open execution tab · x: close run' if run.get('tab') else 'x: close run'),None,run))
        result.append(('',None,None))
    return result


def progress_bar(done, total, width):
    # Leave room for brackets, the percentage and the panel's right margin.
    size = max(1, min(28, width - 9))
    filled = size * done // total if total else 0
    return '[' + '█' * filled + '░' * (size - filled) + ']'


def rows(repo, store=None, *, progress=None, width=80, agents=None, session=None):
    from .progress_agents import Agents
    agents = agents or Agents(repo)
    reader = getattr(agents, 'todo_reader', None) or SnapshotReader()
    result, history_rows = [], []
    try:
        snapshot = reader.read(repo)
        done = sum(task.done for task in snapshot.tasks)
        total = len(snapshot.tasks)
        count_label = 'concluída' if total == 1 else 'concluídas'
        title = f'Projeto · {done} de {total} {count_label}' if total else 'Projeto · nenhuma tarefa'
        percentage = f' {done / total:.0%}' if total else ''
        project = [(title, 'ready', None), (progress_bar(done, total, width) + percentage, 'done', None)]
        group = long_run.load(repo)
        if group:
            tasks = long_run.members(snapshot, group)
            total = len(group)
            done = sum(1 for task in tasks if task and task.done)
            remaining = total - done
            label = 'falta' if remaining == 1 else 'faltam'
            heading = [('Long run', 'ready', None),
                       (f'{done} de {total} concluídas · {done / total:.0%} · {label} {remaining}', 'done', None),
                       (progress_bar(done, total, width), 'done', None)]
            missing = tasks.count(None)
            if missing:
                heading.append((f'{missing} sem correspondência única no TODO.md', 'blocked', None))
            result.extend(heading + [('', None, None)])
        result.extend(project + [('', None, None)])
        if not group:
            result.extend([('Long run · selecione tarefas em Tasks e use Despachar (p).', None, None),
                           ('', None, None)])
        if snapshot.format_version == 1:
            from .project_history import observe
            history = observe(snapshot)
            history_rows.append(('PROJECT HISTORY · observed transitions (TODO is authoritative)',None,None))
            for event in history['events'][-12:]:
                history_rows.append((event['observed_at']+' · '+event['id'][:8]+' · '+
                               event['from']+' → '+event['to']+' · '+event['evidence'],None,None))
    except (OSError, RuntimeError, ValueError) as error:
        result.append(('PROJECT · '+str(error),'blocked',None))
    try:
        from .pane_delivery import panel_lines
        from .project_deliveries import held_deliveries
        lines = panel_lines(held_deliveries(repo, getattr(agents, 'binding_file', None) or getattr(progress, 'binding_file', None)))
        if lines:  # spec #66: a delivery waiting or held for two minutes shows up here until it closes
            result.extend([(lines[0], 'blocked', None)] + [(line, 'blocked', None) for line in lines[1:]] + [('', None, None)])
    except (OSError, ValueError, KeyError, TypeError) as error:
        result.append(('Entregas · ' + str(error), 'blocked', None))
    progress = progress or Progress(repo)
    result.extend(agents.poll(session=session) if session is not None else agents.poll())
    result.extend(session_rows(progress.poll(session=session) if session is not None else progress.poll(), width))
    try:
        result.extend(run_rows(repo, store))
    except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
        result.append(('Cannot read runs: ' + str(error), 'blocked', None))
    return result  # Project history stays in the TODO; spec #21 L43 keeps Progress short.


def panel(screen, repo, binding_file=None):
    from .installation import LoadedRevision
    from .panel_presence import register, unregister
    register(repo, binding_file, LoadedRevision.capture())
    try:
        return _panel(screen, repo, binding_file)
    finally:
        unregister()


def _panel(screen, repo, binding_file=None):
    try:curses.curs_set(0)
    except curses.error:pass
    screen.keypad(True);screen.timeout(1000);curses.mousemask(curses.ALL_MOUSE_EVENTS)
    palette={}
    try:
        if curses.has_colors():
            curses.start_color()
            try:curses.use_default_colors();bg=-1
            except curses.error:bg=curses.COLOR_BLACK
            gray=8 if curses.COLORS>=16 else 7
            for i,(name,color) in enumerate((('ready',12),('working',11),('blocked',9),('review',13),('done',10),('unavailable',7),
                                             ('dot_blocked',9),('dot_working',10),('dot_queued',11),('dot_done',12),('dot_idle',gray),
                                             ('level_ok',10),('level_warn',11),('level_full',9),
                                             ('alarm',curses.COLOR_RED),('rule',12)),1):
                curses.init_pair(i,color if curses.COLORS>=16 else color%8,bg);palette[name]=curses.color_pair(i)
    except curses.error:pass
    selected=offset=0;notice='';armed=None;closing=None
    from .progress_agents import Agents
    agents=Agents(repo,binding_file)
    state=dict(binding_file=binding_file,progress=Progress(repo,binding_file),clean=Controller(repo),width=80,session=None,force=threading.Event(),runs=RunStore(cache=True))

    def compute():
        session = None
        force = state['force'].is_set()
        state['force'].clear()
        if force:
            state['runs'].invalidate()
            if hasattr(agents, 'invalidate'):
                agents.invalidate()
        try:
            if state['binding_file']:
                session=Session.for_panel(state['binding_file'],Path(repo),link=True,previous=state['session'],force=force)
                state['session']=session
                if session.file!=Path(state['binding_file']):
                    state['binding_file']=session.file;state['progress']=Progress(repo,session.file)
                if not session.problem:state['clean'].poll(session.binding)
            cleanup_rows = [(text, 'blocked' if color == 'Blocked' else 'working', None)
                            for text, color, _ in state['clean'].rows()]
        except (RuntimeError, OSError, ValueError, KeyError, TypeError) as error:
            cleanup_rows = [('Session · ' + str(error), 'blocked', None)]
        return rows(repo, store=state['runs'], progress=state['progress'], width=state['width'], agents=agents, session=session) + cleanup_rows

    refresher=Refresher(compute)
    refresher.start()
    screen.timeout(200)
    while True:
        screen.erase();h,w=screen.getmaxyx();state['width']=w
        put(screen,0,'WATCHDOG / PROGRESS',curses.A_BOLD);put(screen,1,Path(repo).name)
        source = refresher.latest() or [('Lendo agentes…', None, None)]
        rendered=[]
        for text,color,run in source:
            if isinstance(run,Item):
                rendered.append((text,color,run))  # spec #21 L39: agent lines are cut, never wrapped
            else:
                rendered.extend((part,color,run) for part in textwrap.wrap(safe(text),max(4,w-2)) or [''])
        selected=min(selected,max(0,len(rendered)-1));page=max(1,h-5)
        offset=min(offset,selected,max(0,len(rendered)-page))
        if selected>=offset+page:offset=selected-page+1
        hits={}
        for i,(text,color,meta) in enumerate(rendered[offset:offset+page],offset):
            attr=curses.A_REVERSE if i==selected else 0
            if isinstance(meta,Item):
                hits[i]=draw_item(screen,i-offset+3,w,meta,text,color,palette,attr,selected=i==selected)
            else:
                put(screen,i-offset+3,text,palette.get(color,0)|attr)
        put(screen,h-1,notice or FOOTER,curses.A_DIM)
        screen.refresh();key=screen.getch()
        if key != -1:
            state['force'].set()
            refresher.now()
        if closing is not None and key!=-1:
            # Spec #21 L41: only Y closes; any other key cancels and is consumed.
            target,closing=closing,None
            if key in (ord('Y'),ord('y')):
                try:notice=agents.close(target);refresher.now()
                except (RuntimeError,OSError,ValueError,KeyError,TypeError) as error:notice=str(error)
            else:notice='Fechamento cancelado'
            continue
        if key!=-1 and key!=ord('x'):notice=''
        if key in (ord('q'), 27, 3):return
        current=rendered[min(selected,len(rendered)-1)][2] if rendered else None
        action=None;mouse=None
        if key==curses.KEY_MOUSE:
            try:mouse=curses.getmouse()
            except curses.error:pass
        if mouse and mouse[4]&(curses.BUTTON4_PRESSED|getattr(curses,'BUTTON5_PRESSED',0)):
            # Spec #21 L43: the wheel scrolls the page and the selection together.
            step=-3 if mouse[4]&curses.BUTTON4_PRESSED else 3
            selected=max(0,min(len(rendered)-1,selected+step));offset=max(0,offset+step)
            continue
        if mouse:
            try:
                _,mx,my,_,mask=mouse
                if 3<=my<h-2 and mask&(curses.BUTTON1_CLICKED|curses.BUTTON1_DOUBLE_CLICKED):
                    index=offset+my-3
                    if index<len(rendered) and isinstance(rendered[index][2],Item):
                        selected=index;current=rendered[index][2]
                        action=next((name for name,x0,x1 in hits.get(index,()) if x0<=mx<x1),None)
                        if current.kind=='header':action='toggle'
                        key=-2 if action is None else key
            except curses.error:pass
        if isinstance(current,Item) and action is None:
            action={ord('i'):'ir',ord('u'):'unblock',10:'toggle',13:'toggle',curses.KEY_ENTER:'toggle'}.get(key)
            if action=='toggle' and current.kind!='header':action=None
        if action and isinstance(current,Item):
            try:
                if action=='ir':notice=agents.go(current)
                elif action=='unblock':notice=agents.unblock(current);refresher.now()
                elif action=='toggle':agents.toggle(current.group);refresher.now()
                elif action=='fechar' and current.closable:
                    closing=current;notice=f'Fechar {current.ticket} ({current.pane})? Y confirma · outra tecla cancela'
            except (RuntimeError,OSError,ValueError,KeyError,TypeError) as error:notice=str(error)
            continue
        if key==-2:continue
        if key == ord('z'):
            try:
                long_run.reset(repo)
                notice = 'Grupo zerado'
                refresher.now()
            except (RuntimeError, OSError, ValueError) as error:
                notice = str(error)
            continue
        if key in (ord('j'),curses.KEY_DOWN):selected+=1
        elif key in (ord('k'),curses.KEY_UP):selected=max(0,selected-1)
        elif key==curses.KEY_NPAGE:selected+=page
        elif key==curses.KEY_PPAGE:selected=max(0,selected-page)
        elif key==curses.KEY_MOUSE and mouse:
            try:
                _,_,y,_,mask=mouse
                if 3<=y<h-2 and mask&(curses.BUTTON1_CLICKED|curses.BUTTON1_DOUBLE_CLICKED):
                    selected=min(len(rendered)-1,max(0,offset+y-3));key=10
            except curses.error:pass
        if key==ord('x') and rendered:
            run=rendered[min(selected,len(rendered)-1)][2]
            if not isinstance(run,dict) or run['phase'] in FINISHED:notice='Select an unfinished run to close'
            elif armed==run['id']:
                try:close(RunStore(),run['id'],'closed by the user in Progress');notice='Run '+run['id'][:8]+' closed; evidence kept'
                except (RuntimeError,OSError,ValueError,KeyError) as error:notice=str(error)
                armed=None
            else:
                armed=run['id'];notice='Press x again to close run '+run['id'][:8]+' (agents are not stopped; evidence is kept)'
            continue
        if key!=-1:armed=None
        if key in (10,13,curses.KEY_ENTER) and rendered:
            run=rendered[min(selected,len(rendered)-1)][2]
            if isinstance(run,dict):
                try:open_run(run)
                except (RuntimeError,OSError,ValueError,KeyError) as error:notice=str(error)


def run(repo, binding_file=None):
    def stop(*_):
        raise KeyboardInterrupt
    previous = {}
    for name in ('SIGINT', 'SIGTERM', 'SIGHUP'):
        if hasattr(signal, name):
            number = getattr(signal, name)
            previous[number] = signal.signal(number, stop)
    try:
        curses.wrapper(panel, Path(repo).resolve(), binding_file)
    except KeyboardInterrupt:
        pass
    finally:
        for number, handler in previous.items():
            signal.signal(number, handler)
