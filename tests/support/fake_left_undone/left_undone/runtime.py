"""Stand-in for the Left Undone identity engine, for the Watchdog tests.

The identity functions are a verbatim copy of left_undone/runtime.py (the engine
the Watchdog loads when `left-undone` is installed), cut down to what `list` and
`status` use. It lets the Python launcher and the Rust binary run against the same
engine without touching the real Left Undone. Tests point WATCHDOG_LEFT_UNDONE_ROOT here.
"""
import hashlib
import json
import os
import re
import subprocess
from dataclasses import asdict, dataclass
from pathlib import Path


def tr(message):
    return message


PROC=Path('/proc')   # Replaced in tests with a fake process table.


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


def raw_herdr(*args,env=None):
    context=os.environ if env is None else env
    p=subprocess.run([context.get('HERDR_BIN_PATH','herdr'),*args],capture_output=True,text=True,timeout=20,env=env)
    if p.returncode:raise RuntimeError(p.stderr.strip()[:700] or tr('Herdr command failed'))
    value=json.loads(p.stdout)
    if 'error' in value:raise RuntimeError(str(value['error']))
    return value['result']


def process_environment(pid):
    return dict(x.split('=',1) for x in (PROC/str(pid)/'environ').read_bytes().decode().split('\0') if '=' in x)


def restore_context():
    """Recover daemon context from an exact native session, never focus/cwd."""
    session=os.environ.get('CODEX_THREAD_ID')
    if not session:raise RuntimeError(tr('Herdr context missing. Run inside Herdr or identify the conversation using the native integration.'))
    keys=('HERDR_ENV','HERDR_PANE_ID','HERDR_TAB_ID','HERDR_WORKSPACE_ID','HERDR_SOCKET_PATH','HERDR_BIN_PATH')
    matches=[]
    for proc in processes():
        if proc['kind']!='codex':continue
        try:
            env=process_environment(proc['pid'])
            pane=proc['pane']
            if env.get('HERDR_ENV')!='1' or env.get('HERDR_PANE_ID')!=pane or not env.get('HERDR_SOCKET_PATH'):continue
            context={k:v for k,v in os.environ.items() if not k.startswith('HERDR_')}
            context.update({k:env[k] for k in keys if k in env})
            agents=raw_herdr('agent','list',env=context)['agents']
            found=[a for a in agents if a.get('agent')=='codex' and a.get('pane_id')==pane and
                   (a.get('agent_session') or {}).get('kind')=='id' and a['agent_session'].get('value')==session]
            if len(found)!=1:continue
            foreground=raw_herdr('pane','process-info','--pane',pane,env=context)['process_info']['foreground_processes']
            if proc['pid'] not in [p['pid'] for p in foreground]:continue
            matches.append(context)
        except (OSError,ValueError,RuntimeError,subprocess.TimeoutExpired):continue
    if len(matches)!=1:raise RuntimeError(tr('Current session UUID or process is missing or ambiguous. Check the native Codex integration.'))
    for key in list(os.environ):
        if key.startswith('HERDR_'):del os.environ[key]
    os.environ.update({key:matches[0][key] for key in keys if key in matches[0]})



def herdr(*args):
    if os.environ.get('HERDR_ENV')!='1':restore_context()
    return raw_herdr(*args)


def process_info(pid):
    p=Path('/proc')/str(pid)
    fields=(p/'stat').read_text().split(') ',1)[1].split()
    env=dict(x.split('=',1) for x in (p/'environ').read_bytes().decode().split('\0') if '=' in x)
    kind=(p/'comm').read_text().strip()
    # Only the interactive foreground process; exclude app-server and analyzers.
    if kind not in ('codex','claude') or env.get('LEFT_UNDONE_ANALYZER') or fields[4]=='0' or fields[2]!=fields[5]:return None
    account=Path(env.get('CODEX_HOME' if kind=='codex' else 'CLAUDE_CONFIG_DIR',str(Path.home()/('.codex' if kind=='codex' else '.claude')))).resolve()
    return {'pid':int(pid),'started':fields[19],'kind':kind,'pane':env.get('HERDR_PANE_ID'),'account':str(account)}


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
                env.get('CODEX_THREAD_ID') or env.get('LEFT_UNDONE_ANALYZER')):continue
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


def processes():
    out=[]
    for path in Path('/proc').glob('[0-9]*'):
        try:
            info=process_info(path.name)
            if info:out.append(info)
        except (OSError,ValueError,UnicodeError):pass
    return out


def resolve_history(kind, account, session):
    if not session or '/' in session or '..' in session:raise RuntimeError(tr('Invalid session ID'))
    root=(Path(account)/('sessions' if kind=='codex' else 'projects')).resolve()
    pattern='**/rollout-*'+session+'.jsonl' if kind=='codex' else '*/'+session+'.jsonl'
    paths=set()
    for p in root.glob(pattern):
        p=p.resolve()
        if not p.is_relative_to(root):continue
        try:
            with p.open() as f:
                for _ in range(50):
                    line=f.readline()
                    if not line:break
                    row=json.loads(line)
                    sid=row.get('payload',{}).get('id') if row.get('type')=='session_meta' else row.get('sessionId')
                    if sid==session:paths.add(p);break
        except (OSError,ValueError):continue
    if len(paths)!=1:raise RuntimeError(tr('Session history is missing or ambiguous for this account'))
    return paths.pop()


DAEMON_CLIENT=('Codex runs on its shared background server (daemon), so Herdr cannot tell which '
               'conversation this pane shows. Start it with codex --no-daemon, or ask it to run marker recovery.')
DAEMON_ORIGIN=('the Codex background server (daemon) was started from this pane and announces other '
               "panes' conversations here. Stop or restart that daemon outside Herdr before using this pane.")


def candidates(*,titles=None):
    live=herdr('agent','list')['agents'];procs=processes();out=[];errors=[]
    reporters=detached_codex_reporters()
    for a in live:
        if a.get('agent') not in ('codex','claude'):continue
        matches=[p for p in procs if p['pane']==a['pane_id'] and p['kind']==a['agent']]
        if a['agent']=='codex' and a['pane_id'] in reporters:
            errors.append(a['pane_id']+': '+tr(DAEMON_ORIGIN));continue
        sid=(a.get('agent_session') or {}).get('value')
        if not sid or a['agent_session'].get('kind')!='id':
            daemon=(a['agent']=='codex' and len(matches)==1 and
                    uses_codex_daemon(matches[0]['pid'],matches[0]['account']))
            errors.append(a['pane_id']+(': '+tr(DAEMON_CLIENT) if daemon else tr(': session not yet identified by Herdr')))
            continue
        if len(matches)!=1:
            errors.append(a['pane_id']+tr(': ambiguous process or account'));continue
        p=matches[0]
        try:history=resolve_history(a['agent'],p['account'],sid)
        except RuntimeError as e:errors.append(a['pane_id']+': '+str(e));continue
        out.append(Binding(a['agent'],sid,p['account'],a['pane_id'],a['terminal_id'],a['workspace_id'],str(history),p['pid'],p['started']))
        if titles is not None:
            titles[a['pane_id']]=a.get('terminal_title_stripped') or a.get('terminal_title') or ''
    return out,errors


def verify_live(binding, live):
    sid=live.get('agent_session') or {}
    if (live.get('pane_id')!=binding.pane or live.get('terminal_id')!=binding.terminal or
        live.get('agent')!=binding.kind or sid.get('kind')!='id' or sid.get('value')!=binding.session):
        raise RuntimeError(tr('Link changed or session unknown. Reopen and select the conversation.'))


class AgentBusy(RuntimeError):
    """A verified agent is working; submission requires an explicit queue choice."""


def verify(binding, ready=False):
    live=herdr('agent','get',binding.pane)['agent']
    verify_live(binding,live)
    foreground=herdr('pane','process-info','--pane',binding.pane)['process_info']['foreground_processes']
    if binding.pid not in [p['pid'] for p in foreground]:
        raise RuntimeError(tr('The verified process no longer occupies the pane'))
    if binding.kind=='codex' and binding.pane in detached_codex_reporters():
        raise RuntimeError(tr('A Codex background server started from this pane can announce other conversations here. Nothing was sent.'))
    p=process_info(binding.pid)
    if not p or any(p[k]!=v for k,v in [('started',binding.started),('kind',binding.kind),('pane',binding.pane),('account',binding.account)]):
        raise RuntimeError(tr('Process or account changed. Reopen the panel.'))
    if resolve_history(binding.kind,binding.account,binding.session)!=Path(binding.history):
        raise RuntimeError(tr('Session history changed'))
    if ready and live.get('agent_status') not in ('idle','done'):
        if live.get('agent_status')=='working':raise AgentBusy(tr('Agent is working'))
        raise RuntimeError(tr('Wait for the agent to finish. Nothing was sent.'))
    return live

