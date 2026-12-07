"""Claude and Codex identity from native Herdr + exact account transcript, on all OSes.

No database or clipboard dependency. Missing process evidence fails closed.
"""
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
from sys import platform

try:
    import psutil
except ImportError:
    psutil = None

from .herdr import Herdr


@dataclass
class Binding:
    kind: str
    session: str
    account: str
    pane: str
    terminal: str
    workspace: str
    history: str
    pid: int
    started: str

    @property
    def key(self):
        return hashlib.sha256((self.kind+'\0'+self.account+'\0'+self.session).encode()).hexdigest()


def herdr(*args):
    if platform == 'linux' and os.environ.get('HERDR_ENV') != '1':
        restore_context()
    return Herdr().call(*args)


PROC = Path('/proc')


def process_environment(pid):
    return dict(x.split('=',1) for x in (PROC/str(pid)/'environ').read_bytes().decode().split('\0') if '=' in x)


def restore_context():
    """Recover Linux daemon context from an exact native session, never focus or cwd."""
    session = os.environ.get('CODEX_THREAD_ID')
    if not session:
        raise RuntimeError('Herdr context missing. Run inside Herdr or identify the conversation using the native integration.')
    keys = ('HERDR_ENV', 'HERDR_PANE_ID', 'HERDR_TAB_ID', 'HERDR_WORKSPACE_ID',
            'HERDR_SOCKET_PATH', 'HERDR_BIN_PATH')
    matches = []
    for process in processes():
        if process['kind'] != 'codex':
            continue
        try:
            env = process_environment(process['pid'])
            pane = process['pane']
            if env.get('HERDR_ENV') != '1' or env.get('HERDR_PANE_ID') != pane or not env.get('HERDR_SOCKET_PATH'):
                continue
            context = {k:v for k,v in os.environ.items() if not k.startswith('HERDR_')}
            context.update({k:env[k] for k in keys if k in env})
            api = Herdr(env=context)
            agents = api.call('agent','list')['agents']
            found = [a for a in agents if a.get('agent') == 'codex' and a.get('pane_id') == pane
                     and (a.get('agent_session') or {}).get('kind') == 'id'
                     and a['agent_session'].get('value') == session]
            if len(found) != 1:
                continue
            foreground = api.call('pane','process-info','--pane',pane)['process_info']['foreground_processes']
            if process['pid'] in [p['pid'] for p in foreground]:
                matches.append(context)
        except (OSError, ValueError, RuntimeError, KeyError):
            continue
    if len(matches) != 1:
        raise RuntimeError('Current session UUID or process is missing or ambiguous. Check the native Codex integration.')
    for key in list(os.environ):
        if key.startswith('HERDR_'):
            del os.environ[key]
    os.environ.update({key:matches[0][key] for key in keys if key in matches[0]})


def detached_codex_reporters():
    """Herdr panes that a Codex process outside the pane reports conversations to.

    Herdr's Codex SessionStart hook announces each new conversation on the pane named
    by HERDR_PANE_ID of the process that runs the hook. The shared Codex background
    server (daemon) runs hooks for every client, with the environment of the pane that
    first started it, so it announces other panes' conversations on that pane. Any such
    pane is untrustworthy. A process carrying CODEX_THREAD_ID is skipped by the hook."""
    out={}
    for path in PROC.glob('[0-9]*'):
        try:
            if (path/'comm').read_text().strip()!='codex':continue
            fields=(path/'stat').read_text().split(') ',1)[1].split()
            if fields[4]!='0':continue   # Has a terminal: an interactive client, not the daemon.
            env=process_environment(path.name)
            if (env.get('HERDR_ENV')!='1' or not env.get('HERDR_PANE_ID') or
                env.get('CODEX_THREAD_ID') or env.get('WATCHDOG_ANALYZER')):continue
            out.setdefault(env['HERDR_PANE_ID'],int(path.name))
        except (OSError,ValueError,IndexError,UnicodeError):pass
    return out


def codex_daemon_running(account):
    """Whether a detached Codex app-server serves this account (used only to explain)."""
    for path in PROC.glob('[0-9]*'):
        try:
            if (path/'comm').read_text().strip()!='codex':continue
            if (path/'stat').read_text().split(') ',1)[1].split()[4]!='0':continue
            if b'app-server' not in (path/'cmdline').read_bytes().split(b'\0'):continue
            env=process_environment(path.name)
            home=Path(env.get('CODEX_HOME',str(Path.home()/'.codex'))).resolve()
            if str(home)==str(account):return True
        except (OSError,ValueError,IndexError,UnicodeError):pass
    return False


def uses_codex_daemon(pid, account):
    try:argv=(PROC/str(pid)/'cmdline').read_bytes().split(b'\0')
    except OSError:return False
    return b'--no-daemon' not in argv and codex_daemon_running(account)


def linux_process_info(pid):
    path = PROC/str(pid)
    fields = (path/'stat').read_text().split(') ', 1)[1].split()
    env = process_environment(pid)
    kind = (path/'comm').read_text().strip()
    if (kind not in ('codex', 'claude') or env.get('WATCHDOG_ANALYZER')
            or fields[4] == '0' or fields[2] != fields[5]):
        return None
    account = Path(env.get('CODEX_HOME' if kind == 'codex' else 'CLAUDE_CONFIG_DIR',
                           str(Path.home()/('.codex' if kind == 'codex' else '.claude')))).resolve()
    return dict(pid=int(pid), started=fields[19], kind=kind,
                pane=env.get('HERDR_PANE_ID'), account=str(account))


def process_info(pid):
    if platform == 'linux':
        try:
            return linux_process_info(pid)
        except (OSError, ValueError, IndexError) as error:
            raise RuntimeError('Process/account identity unavailable: '+str(error)) from error
    if psutil is None:
        raise RuntimeError('Process dependency unavailable; run Watchdog install.py')
    try:
        process = psutil.Process(int(pid))
        kind = process.name().lower().removesuffix('.exe')
        if kind not in ('codex', 'claude'):
            return None
        env = process.environ()
        if env.get('WATCHDOG_ANALYZER') or not env.get('HERDR_PANE_ID'):
            return None
        account = Path(env.get('CODEX_HOME' if kind == 'codex' else 'CLAUDE_CONFIG_DIR',
                               str(Path.home()/('.codex' if kind == 'codex' else '.claude')))).resolve()
        started = str(process.create_time())
        return dict(pid=int(pid), started=started, kind=kind,
                    pane=env['HERDR_PANE_ID'], account=str(account))
    except (psutil.Error, OSError, ValueError, IndexError) as error:
        raise RuntimeError('Process/account identity unavailable: '+str(error)) from error


def processes():
    result = []
    if platform == 'linux':
        for path in PROC.glob('[0-9]*'):
            try:
                info = process_info(path.name)
                if info:
                    result.append(info)
            except RuntimeError:
                continue
        return result
    # Herdr abstracts Unix foreground groups and Windows process descendants.
    for live in herdr('agent','list')['agents']:
        if live.get('agent') not in ('codex', 'claude'):
            continue
        try:
            pane = live['pane_id']
            foreground = herdr('pane','process-info','--pane',pane)['process_info']['foreground_processes']
            for process in foreground:
                info = process_info(process['pid'])
                if info and info['kind'] == live['agent'] and info['pane'] == pane:
                    result.append(info)
        except (RuntimeError, KeyError):
            continue
    return result


def resolve_history(kind, account, session):
    if kind not in ('codex','claude') or not re.fullmatch(r'[A-Za-z0-9_-]+', session or ''):
        raise RuntimeError('Invalid session ID')
    root = (Path(account)/('sessions' if kind == 'codex' else 'projects')).resolve()
    pattern = '**/rollout-*'+session+'.jsonl' if kind == 'codex' else '*/'+session+'.jsonl'
    found = set()
    for path in root.glob(pattern):
        path = path.resolve()
        if not path.is_relative_to(root):
            continue
        try:
            with path.open(encoding='utf-8') as stream:
                for _ in range(50):
                    line = stream.readline(4*1024*1024)
                    if not line:
                        break
                    row = json.loads(line)
                    sid = row.get('payload',{}).get('id') if row.get('type') == 'session_meta' else row.get('sessionId')
                    if sid == session:
                        found.add(path)
                        break
        except (OSError, ValueError, AttributeError):
            continue
    if len(found) != 1:
        raise RuntimeError('Session history is missing or ambiguous for this account')
    return found.pop()


def project_root(directory):
    path = Path(directory).resolve()
    try:
        result = subprocess.run(['git','-C',str(path),'rev-parse','--show-toplevel'],
                                env={k:v for k,v in os.environ.items() if not k.startswith('GIT_')},
                                capture_output=True,text=True,timeout=5)
        if result.returncode == 0:
            return Path(result.stdout.strip()).resolve()
    except (OSError, subprocess.TimeoutExpired):
        pass
    return path


def binding_project(binding):
    try:
        with Path(binding.history).open('rb') as stream:
            remaining = 4*1024*1024
            for _ in range(1000):
                line = stream.readline(remaining+1)
                remaining -= len(line)
                if not line or remaining < 0:
                    break
                text = line.decode('utf-8')
                try:
                    row = json.loads(text)
                except ValueError:
                    continue
                if not isinstance(row, dict):
                    continue
                if binding.kind == 'codex':
                    if row.get('type') != 'session_meta':
                        continue
                    meta = row.get('payload')
                    identity = 'id'
                else:
                    meta, identity = row, 'sessionId'
                if isinstance(meta, dict) and meta.get(identity) == binding.session:
                    cwd = meta.get('cwd')
                    if isinstance(cwd, str) and Path(cwd).is_absolute():
                        return project_root(cwd)
    except (OSError, ValueError):
        pass
    return None


DAEMON_CLIENT=('Codex runs on its shared background server (daemon), so Herdr cannot tell which '
               'conversation this pane shows. Start it with codex --no-daemon, or ask it to run marker recovery.')
DAEMON_ORIGIN=('the Codex background server (daemon) was started from this pane and announces other '
               "panes' conversations here. Stop or restart that daemon outside Herdr before using this pane.")


def candidates(*,titles=None):
    live=herdr('agent','list')['agents'];procs=processes();out=[];errors=[]
    reporters=detached_codex_reporters() if platform == 'linux' else {}
    for a in live:
        if a.get('agent') not in ('codex','claude'):continue
        matches=[p for p in procs if p['pane']==a['pane_id'] and p['kind']==a['agent']]
        if a['agent']=='codex' and a['pane_id'] in reporters:
            errors.append(a['pane_id']+': '+(DAEMON_ORIGIN));continue
        sid=(a.get('agent_session') or {}).get('value')
        if not sid or a['agent_session'].get('kind')!='id':
            daemon=(a['agent']=='codex' and len(matches)==1 and
                    platform == 'linux' and uses_codex_daemon(matches[0]['pid'],matches[0]['account']))
            errors.append(a['pane_id']+(': '+(DAEMON_CLIENT) if daemon else (': session not yet identified by Herdr')))
            continue
        if len(matches)!=1:
            errors.append(a['pane_id']+(': ambiguous process or account'));continue
        p=matches[0]
        try:history=resolve_history(a['agent'],p['account'],sid)
        except RuntimeError as e:errors.append(a['pane_id']+': '+str(e));continue
        out.append(Binding(a['agent'],sid,p['account'],a['pane_id'],a['terminal_id'],a['workspace_id'],str(history),p['pid'],p['started']))
        if titles is not None:
            titles[a['pane_id']]=a.get('terminal_title_stripped') or a.get('terminal_title') or ''
    return out,errors

class AgentBusy(RuntimeError):
    pass


def verify(binding, ready=False):
    live = herdr('agent','get',binding.pane)['agent']
    native = live.get('agent_session') or {}
    if (live.get('pane_id'),live.get('terminal_id'),live.get('agent'),native.get('kind'),native.get('value')) != (
            binding.pane,binding.terminal,binding.kind,'id',binding.session):
        raise RuntimeError('Link changed or session unknown. Reopen and select the conversation.' if platform == 'linux' else 'Native conversation identity changed')
    foreground = herdr('pane','process-info','--pane',binding.pane)['process_info']['foreground_processes']
    if binding.pid not in [p['pid'] for p in foreground]:
        raise RuntimeError('The verified process no longer occupies the pane')
    if platform == 'linux' and binding.kind == 'codex' and binding.pane in detached_codex_reporters():
        raise RuntimeError('A Codex background server started from this pane can announce other conversations here. Nothing was sent.')
    proc = process_info(binding.pid)
    if not proc or any(proc[key] != getattr(binding,key) for key in ('started','kind','pane','account')):
        raise RuntimeError('Process or account changed. Reopen the panel.')
    if resolve_history(binding.kind,binding.account,binding.session) != Path(binding.history):
        raise RuntimeError('Session history changed')
    if ready and live.get('agent_status') not in ('idle','done'):
        raise AgentBusy('Wait for the agent to finish')
    return live


def send(binding, message):
    verify(binding, ready=True)
    from .pane_delivery import send as deliver
    return deliver(binding.pane,message,api=Herdr())


def queue(binding, message):
    raise RuntimeError('Native queue unavailable in portable Codex runtime; use verified pane delivery')
