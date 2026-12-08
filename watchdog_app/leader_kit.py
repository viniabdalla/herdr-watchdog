"""Leader tools: isolated executors, retained contracts, explicit issue closure.

The versioned project registry is public input for Progress and review tools.
No scheduler, polling, integration, push or implicit retry lives here.
"""
import argparse
import ast
from datetime import date
import json
from pathlib import Path
import re
import shlex
import sys
import time
import uuid

from .herdr import Herdr
from .mission_launch import command, git
from .pane_delivery import DeliveryPending, pane_lock, send
from .store import atomic

ROOT = Path(__file__).resolve().parents[1]
DISPATCH = ROOT/'docs/dispatch.md'


def configuration(repo):
    text = (repo/'AGENTS.md').read_text()
    match = re.search(r'^## Dispatch\s*\n(.*?)(?=^## |\Z)', text, re.M | re.S)
    if not match:
        raise RuntimeError('AGENTS.md precisa da seção Dispatch')
    section = match[1]
    for label in ('Branch de integração', 'Checkout de integração', 'Harness dos executores',
                  'Modelo dos executores', 'Esforço dos executores', 'Permissões dos executores',
                  'Testes obrigatórios', 'Testes do executor', 'Testes da integração',
                  'Limites', 'Sempre porta única', 'Registro de tarefas'):
        found = re.search(r'^'+label+r':\s*([^\n]+)', section, re.M)
        if found and re.search(r'<[^<>\n]+>', found[1]):
            raise RuntimeError('Dispatch field '+label+' still holds a placeholder')
    values = {}
    for key, label in (('integration', 'Branch de integração'),
                       ('model', 'Modelo dos executores'),
                       ('effort', 'Esforço dos executores'),
                       ('permissions', 'Permissões dos executores')):
        found = re.search(r'^'+label+r':\s*([^\n]+)', section, re.M)
        if not found or not found[1].strip(' `<>'):
            raise RuntimeError('Dispatch precisa de '+label)
        values[key] = found[1].strip().strip('`')
    efforts = {'médio':'medium', 'medio':'medium', 'baixo':'low', 'alto':'high'}
    values['effort'] = efforts.get(values['effort'].lower(), values['effort'])
    if values['effort'] not in ('minimal','low','medium','high','xhigh','max'):
        raise RuntimeError('Esforço dos executores inválido')
    if values['permissions'].lower() not in ('full access','danger-full-access','workspace-write','read-only'):
        raise RuntimeError('Permissões dos executores não reconhecidas')
    harness = re.search(r'^Harness dos executores:\s*([^\n]+)', section, re.M)
    values['harness'] = harness[1].strip().strip('`<>').lower() if harness else 'codex'
    if values['harness'] not in HARNESSES:
        raise RuntimeError('Harness dos executores deve ser codex ou claude')
    ledger = re.search(r'^Registro de tarefas:\s*([^\n]+)', section, re.M)
    values['task_ledger'] = ledger[1].strip().strip('`') if ledger else ''
    values['dispatch'] = section.strip()
    return values


HARNESSES = ('codex', 'claude')


def agent_arguments(harness, model, effort, permissions):
    """Command line for the executor CLI; only the start differs between providers."""
    permissions = permissions.lower()
    if harness == 'claude':
        mode = {'full access': ['--dangerously-skip-permissions'],
                'danger-full-access': ['--dangerously-skip-permissions'],
                'workspace-write': ['--permission-mode', 'acceptEdits'],
                'read-only': ['--permission-mode', 'plan']}[permissions]
        effort = {'minimal': 'low'}.get(effort, effort)
        return ['--model', model, '--effort', effort, *mode]
    sandbox = {'full access': 'danger-full-access'}.get(permissions, permissions)
    return ['--no-daemon', '--model', model, '--sandbox', sandbox, '--ask-for-approval', 'never',
            '-c', 'model_reasoning_effort='+json.dumps(effort)]


def ignored_directories(repo):
    """Local Git exclusions work in arbitrary projects without editing tracked files."""
    directory = Path(git(repo, 'rev-parse', '--path-format=absolute', '--git-common-dir'))
    exclude = directory/'info/exclude'
    exclude.parent.mkdir(parents=True, exist_ok=True)
    existing = exclude.read_text() if exclude.exists() else ''
    missing = [p for p in ('/.worktrees/', '/.watchdog/') if p not in existing.splitlines()]
    if missing:
        with exclude.open('a') as stream:
            stream.write(('\n' if existing and not existing.endswith('\n') else '')+'\n'.join(missing)+'\n')


def registry(repo):
    path = repo/'.watchdog/executors.json'
    if not path.exists():
        return {'version':1, 'project':str(repo), 'executors':[]}
    value = json.loads(path.read_text())
    if value.get('version') != 1 or value.get('project') != str(repo):
        raise RuntimeError('Registro de executores pertence a outro projeto ou versão')
    return value


def executors(repo, group=None):
    """Reconcile positive arrival evidence before listing the persisted observations."""
    repo = Path(repo).resolve()
    value = registry(repo)
    if any(needs_recovery(r) for r in value['executors']):
        with pane_lock('kit:'+str(repo)):
            value = registry(repo)
            changed = False
            for record in value['executors']:
                if not needs_recovery(record):
                    continue
                before = dict(record)
                arrived(record)
                if not record.get('session'):
                    try:
                        live = Herdr(record.get('herdr_session')).checked(
                            dict(pane_id=record['pane'], terminal_id=record['terminal']))
                        native = live.get('agent_session') or {}
                        if live.get('agent') == record.get('harness', 'codex') and native.get('kind') == 'id':
                            record['session'] = native.get('value')
                    except (OSError, RuntimeError, ValueError, KeyError, TypeError):
                        pass  # Arrival evidence remains valid after a pane closes.
                changed |= record != before
            if changed:
                atomic(repo/'.watchdog/executors.json', value)
    return dict(value, executors=[r for r in value['executors'] if group is None or r['group'] == group])


def needs_recovery(record):
    confirmed = bool(record.get('ready'))
    if not confirmed and record.get('contract_receipt'):
        try:
            confirmed = json.loads(Path(record['contract_receipt']).read_text()) is True
        except (OSError, ValueError):
            pass
    return confirmed and (record.get('state') != 'ready' or bool(record.get('error')) or not record.get('session'))


def arrived(record):
    """A consumed contract or executor notice supersedes an opening error (#93 L23-24)."""
    error = record.pop('error', None)
    if error:
        record.setdefault('error_history', []).append(error)
    record.update(state='ready', operation=None)
    record.pop('delivery_status', None)


def error_text(error):
    """Extract Herdr's human reason from JSON (or its legacy Python representation)."""
    raw = str(error)
    start = raw.find('{')
    if start >= 0:
        for parse in (json.loads, ast.literal_eval):
            try:
                value = parse(raw[start:])
                while isinstance(value, dict):
                    value = value.get('message') or value.get('error')
                if isinstance(value, str) and value:
                    return value
            except (ValueError, SyntaxError, TypeError):
                pass
    return raw


def record_check(repo, *, group, ticket, step, summary):
    """Persist a leader-confirmed inspection, without contacting any agent."""
    repo = Path(repo).resolve()
    if step not in (1, 2, 3) or not summary.strip():
        raise RuntimeError('Checagem exige etapa 1–3 e resumo')
    with pane_lock('kit:'+str(repo)):
        data = registry(repo)
        matches = [r for r in data['executors'] if r['group'] == group and r['ticket'] == ticket]
        if len(matches) != 1:
            raise RuntimeError('Executor sem correspondência única no grupo')
        record = matches[0]
        checks = record.setdefault('checks', [])
        if step != len(checks) + 1:
            raise RuntimeError('Registre cada checagem em ordem, sem repetir etapas')
        checks.append(dict(step=step, checked_at=time.time(), summary=summary.strip()))
        atomic(repo/'.watchdog/executors.json', data)
        return record


def mark_notice(start, *, pane, ticket, event, detail):
    """Spec #21 L33: BLOQUEIO marks the worker blocked; `pronto` clears it.

    Walks up from the worker's directory to the project registry. Never raises:
    the notice itself is what matters to the leader.
    """
    try:
        for folder in [Path(start).resolve(), *Path(start).resolve().parents]:
            target = folder/'.watchdog/executors.json'
            if not target.is_file():
                continue
            with pane_lock('kit:'+str(folder)):
                data = registry(folder)
                matches = [r for r in data['executors'] if r.get('pane') == pane and r.get('ticket') == ticket]
                if len(matches) != 1:
                    continue
                record = matches[0]
                arrived(record)
                if event == 'BLOQUEIO':
                    record['blocked'] = dict(reason=detail, at=time.time())
                else:
                    record.pop('blocked', None)
                    record['ready'] = dict(commit=detail, at=time.time())
                atomic(target, data)
                return record
    except (OSError, RuntimeError, ValueError, KeyError, TypeError):
        return None
    return None


def unblock(repo, *, group, ticket):
    """Spec #21 L42: the leader clears a block after answering the worker."""
    repo = Path(repo).resolve()
    with pane_lock('kit:'+str(repo)):
        data = registry(repo)
        matches = [r for r in data['executors'] if r['group'] == group and r['ticket'] == ticket]
        if len(matches) != 1:
            raise RuntimeError('Executor sem correspondência única no grupo')
        matches[0].pop('blocked', None)
        atomic(repo/'.watchdog/executors.json', data)
        return matches[0]


def ledger_issue(repo, acceptance):
    path = repo/acceptance
    if path.is_file():
        source = path.read_text()
        header = re.match(r'---\n(.*?)\n---', source, re.S)
        number = re.search(r'^number:[ \t]*([0-9]+)[ \t]*$', header[1], re.M) if header else None
        if number:
            return number[1]
    number = re.match(r'([0-9]+)(?:[-.]|$)', acceptance.rsplit('/', 1)[-1])
    if number:
        return number[1]
    raise RuntimeError('Ledger record needs an issue number in the acceptance pointer or its frontmatter')


def ledger_step(record, config):
    if not config.get('task_ledger'):
        return ''
    repo = Path(record['project'])
    worktree = Path(record['worktree']).relative_to(repo).as_posix()
    issue = ledger_issue(repo, record['acceptance'])
    values = dict(command=config['task_ledger'],
                  prefix=f"{repo.name} · {record['ticket']} (#{issue}) · {worktree}: ",
                  agent='claude-code' if record.get('harness') == 'claude' else 'codex-cli',
                  model=record['model'])
    template = (ROOT/'docs/templates/task-ledger-contract.md').read_text()
    return re.sub(r'\{\{(command|prefix|agent|model)\}\}', lambda m: values[m[1]], template)+'\n'


def contract(record, config):
    notice = shlex.join([str(ROOT/'watchdog'), 'aviso', '--lider', record['leader'],
                         '--pane', record['pane'], '--ticket', record['ticket']] +
                        (['--session',record['herdr_session']] if record['herdr_session'] else []))
    ledger = ledger_step(record, config)
    if record.get('review_axis'):
        axis = record['review_axis']
        template = DISPATCH.read_text().split('### Contrato-modelo '+axis+'\n', 1)[1].split('\n### ', 1)[0]
        return (f"Revisor {axis} · grupo {record['group']}\n"
                f"Projeto: {record['project']}\nWorktree: {record['worktree']}\nBranch: {record['branch']}\n"
                f"Pane próprio: {record['pane']}\nPane líder: {record['leader']}\n"
                f"Intervalo fixo: {record['review_base']}..{record['review_head']}\n"
                f"Aceite: {record['acceptance']}\nSpec/plano: {record['spec']}\n"
                f"Relatório: {record['report']}\nLeia {DISPATCH}.\n\n{template}\n"
                f"{ledger}Aviso após salvar: {notice} pronto --commit {record['review_head']} "
                f"--testes 'revisão somente leitura' --resumo 'Relatório {record['report']}; N achados; pior: SEVERIDADE'\n"
                f"Dúvida não decidida: {notice} BLOQUEIO --duvida TEXTO\n")
    footer = DISPATCH.read_text().split('## Rodapé comum do contrato\n',1)[1].split('### CLI de aviso',1)[0]
    glossary = 'GLOSSARY.md, ' if (Path(record['project'])/'GLOSSARY.md').is_file() else ''
    if not glossary:
        footer = footer.replace(' e `GLOSSARY.md`', '')
    return (f"Executor {record['ticket']} · grupo {record['group']}\n"
            f"Harness e modelo deste executor: {record.get('harness', 'codex')} · {record['model']}\n"
            f"Projeto: {record['project']}\nWorktree: {record['worktree']}\nBranch: {record['branch']}\n"
            f"Pane próprio: {record['pane']}\nPane líder: {record['leader']}\n"
            f"Aceite: {record['acceptance']}\nSpec/plano: {record['spec']}\n"
            f"Leia {glossary}AGENTS.md (## Dispatch) e {DISPATCH}.\n"
            f"Configuração do projeto:\n{config['dispatch']}\n\n"
            f"{footer}\nAntes do último commit: git merge {shlex.quote(config['integration'])}; "
            "execute os testes obrigatórios do Dispatch. Não abra outros executores.\n"
            f"{ledger}Pronto: {notice} pronto --commit SHA --testes RESULTADO --resumo RESUMO\n"
            f"Dúvida não decidida: {notice} BLOQUEIO --duvida TEXTO\n")


def open_executor(repo, *, ticket, group, leader, workspace, leva, acceptance, spec,
                  dependencies=(), capacity=4, session=None, review_axis=None,
                  review_base=None, review_head=None, harness=None, model=None):
    repo = Path(repo).resolve()
    if not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_-]{0,39}', ticket):
        raise RuntimeError('Ticket deve ser um identificador simples')
    if capacity < 1:
        raise RuntimeError('Capacidade deve ser positiva')
    config = configuration(repo)
    if config['task_ledger']:
        ledger_issue(repo, acceptance)
    harness = (harness or config['harness']).lower()
    if harness not in HARNESSES:
        raise RuntimeError('Harness deve ser codex ou claude')
    model = model or config['model']
    if harness == 'claude' and not model.startswith(('claude', 'opus', 'sonnet', 'haiku', 'fable')):
        raise RuntimeError('Modelo '+model+' não é do Claude; informe --modelo')
    base = git(repo, 'rev-parse', '--verify', 'refs/heads/'+config['integration'])
    if any((review_axis, review_base, review_head)):
        if review_axis not in ('Standards', 'Spec') or not review_base or not review_head:
            raise RuntimeError('Revisor exige eixo, base e fim do intervalo')
        review_base = git(repo, 'rev-parse', '--verify', '--end-of-options', review_base+'^{commit}')
        review_head = git(repo, 'rev-parse', '--verify', '--end-of-options', review_head+'^{commit}')
        base = review_head
    api = Herdr(session)
    # Same mechanism as T6, different key: serialize project registry mutations,
    # while send() independently holds the actual target pane through Enter.
    with pane_lock('kit:'+str(repo)):
        data = registry(repo)
        if any(r['ticket'] == ticket and r['group'] == group for r in data['executors']):
            raise RuntimeError('Executor já registrado; confira antes de repetir')
        ignored_directories(repo)
        run_dir = repo/'.watchdog/run'/date.today().isoformat()
        run_dir.mkdir(parents=True, exist_ok=True)
        identity = uuid.uuid4().hex
        branch = 'watchdog/'+identity[:8]+'/'+ticket
        tree = repo/'.worktrees'/ticket
        if tree.exists():
            raise RuntimeError('Worktree já existe; preserve e confira antes de repetir')
        record = dict(id=identity, project=str(repo), group=group, ticket=ticket, leader=leader,
                      workspace=workspace, leva=leva, dependencies=list(dependencies),
                      branch=branch, integration=config['integration'], base=base, worktree=str(tree),
                      acceptance=acceptance, spec=spec, harness=harness, model=model, effort=config['effort'],
                      herdr_session=session, pane=None, terminal=None, session=None, tab=None,
                      contract=str(run_dir/(ticket+'-'+identity[:8]+'-contrato.md')),
                      state='preparing', operation='worktree', created=date.today().isoformat(),
                      created_at=time.time())
        if review_axis:
            record.update(review_axis=review_axis, review_base=review_base, review_head=review_head,
                          report=str(run_dir/(ticket+'-'+identity[:8]+'-relatorio.md')))
        data['executors'].append(record)
        save = lambda: atomic(repo/'.watchdog/executors.json', data)
        save()
        try:
            git(repo, 'worktree', 'add', '-b', branch, str(tree), base)
            record['operation'] = 'pane'; save()
            # Later dependent tasks follow the dependency's leva. Inspect live
            # occupancy, including panes not created by the kit; never overfill.
            eligible = [r for r in data['executors'] if r is not record and r['group'] == group
                        and r['workspace'] == workspace and r.get('herdr_session') == session
                        and r['state'] == 'ready']
            candidates = [r for r in reversed(eligible) if r['ticket'] in dependencies]
            candidates += [r for r in reversed(eligible) if r['leva'] == leva and r not in candidates]
            target = None
            if candidates:
                live = api.call('pane','list','--workspace',workspace)['panes']
                for candidate in candidates:
                    members = [p for p in live if p['tab_id'] == candidate['tab']]
                    anchor = next((p for p in members if p['pane_id'] == candidate['pane']
                                   and p['terminal_id'] == candidate['terminal']), None)
                    if anchor and len(members) < capacity:
                        target = anchor; record['leva'] = candidate['leva']; break
            if target:
                pane = api.call('pane','split',target['pane_id'],'--direction','down',
                                '--cwd',str(tree),'--no-focus')['pane']
            else:
                pane = api.call('tab','create','--workspace',workspace,'--cwd',str(tree),
                                '--label',leva,'--no-focus')['root_pane']
            record.update(pane=pane['pane_id'], terminal=pane['terminal_id'], tab=pane['tab_id'], operation='start')
            save()
            Path(record['contract']).write_text(contract(record,config))
            api.call('agent','start','wd-'+identity[:12], '--kind',harness,'--pane',record['pane'],
                     '--timeout','15000','--',*agent_arguments(harness, model, config['effort'],
                                                               config['permissions']))
            live = api.checked(pane)
            if live.get('agent') != harness:
                raise RuntimeError('Harness do executor não confirmado')
            native = live.get('agent_session') or {}
            record['session'] = native.get('value') if native.get('kind') == 'id' else None
            record['operation'] = 'contract'; save()
            # Spec #66, story 36: the contract goes through the Entrega's send door, which holds the pane
            # lock itself; a contract that cannot be confirmed stays saved and is never pasted twice.
            receipt = Path(record['contract']).with_suffix('.receipt.json')
            atomic(receipt, False)
            record['contract_receipt'] = str(receipt)
            save()
            try:
                send(record['pane'], Path(record['contract']).read_text(), api=api,
                     on_confirm=dict(path=str(receipt), expected=False, value=True))
            except DeliveryPending:
                record.update(state='waiting_contract', delivery_status=(
                    'Contrato guardado; esvazie o compositor ou aperte Enter no pane '+record['pane']+
                    '; confirmação automática, sem reenviar.'))
                save()
                return record
            live = api.checked(pane)
            if live.get('agent') != harness:
                raise RuntimeError('Harness mudou após submissão do contrato')
            native = live.get('agent_session') or {}
            record['session'] = native.get('value') if native.get('kind') == 'id' else None
            record.update(state='ready', operation=None); save()
            return record
        except Exception as error:
            reason = error_text(error)
            record.update(state='failed', error=reason); save()
            raise RuntimeError('Abertura não confirmada; recursos preservados, sem repetição automática: '+reason) from error


def close_issue(repo, *, issue, copy, comment):
    repo = Path(repo).resolve()
    path = (repo/copy).resolve()
    if not path.is_relative_to(repo) or not path.is_file():
        raise RuntimeError('Cópia local deve existir dentro do projeto')
    text = path.read_text()
    frontmatter = re.match(r'\A---\n(.*?)\n---(?:\n|$)', text, re.S)
    if not frontmatter:
        raise RuntimeError('Cópia local precisa de cabeçalho YAML válido')
    if not re.search(r'^number:\s*'+str(issue)+r'\s*$',frontmatter[1],re.M):
        raise RuntimeError('Número da cópia não corresponde à issue')
    if not comment.strip():
        raise RuntimeError('Comentário de evidências obrigatório')
    gh = lambda *args: command(['gh','issue',*args],cwd=repo)
    # Check status before mutation; closing an already closed issue must still
    # publish its evidence comment (gh close --comment silently drops it).
    existing = json.loads(gh('view',str(issue),'--json','number,state,comments'))
    if existing['number'] != issue:
        raise RuntimeError('Issue consultada não corresponde ao número solicitado')
    ignored_directories(repo)
    folder = repo/'.watchdog/run'/date.today().isoformat()
    folder.mkdir(parents=True,exist_ok=True)
    evidence = folder/(str(issue)+'-'+uuid.uuid4().hex[:8]+'-comentario.md')
    evidence.write_text(comment)
    if not any(entry.get('body') == comment for entry in existing['comments']):
        gh('comment',str(issue),'--body-file',str(evidence))
    if existing['state'].upper() != 'CLOSED':
        gh('close',str(issue))
    current = json.loads(gh('view',str(issue),'--json','number,title,body,labels,state,comments,url'))
    if current['number'] != issue or current['state'].upper() != 'CLOSED':
        raise RuntimeError('Fechamento não confirmado; confira issue antes de repetir')
    # Keep project-specific frontmatter such as parent/blocked_by, while taking
    # body, state and complete comments from the authoritative tracker.
    header = '\n'+frontmatter[1]+'\n'
    fields = {'number':str(issue), 'title':json.dumps(current['title'],ensure_ascii=False),
              'state':'closed', 'labels':json.dumps([v['name'] for v in current['labels']]),
              'url':current['url'], 'updated':date.today().isoformat()}
    for key,value in fields.items():
        if re.search(r'^'+key+':.*$',header,re.M):
            header = re.sub(r'^'+key+':.*$',lambda m:key+': '+value,header,flags=re.M)
        else:header += key+': '+value+'\n'
    result = '---'+header+'---\n\n'+current['body']+'\n'
    if current['comments']:
        result += '\n## Comentários\n'
        for entry in current['comments']:
            result += '\n### '+entry['createdAt']+' · '+entry['author']['login']+'\n\n'+entry['body']+'\n'
    # Only replace the copy after verified remote success. The evidence file
    # remains available if gh fails at any stage, without an automatic resend.
    temporary = path.with_name('.'+path.name+'.'+uuid.uuid4().hex+'.tmp')
    try:
        temporary.write_text(result)
        temporary.replace(path)
    finally:temporary.unlink(missing_ok=True)
    return {'issue':issue,'state':'closed','copy':str(path),'comment':str(evidence)}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest='action',required=True)
    opening = actions.add_parser('abrir')
    for flag in ('ticket','grupo','lider','workspace','leva','aceite','spec'):
        opening.add_argument('--'+flag,required=True)
    opening.add_argument('--depende',action='append',default=[])
    opening.add_argument('--capacidade',type=int,default=4)
    opening.add_argument('--session')
    opening.add_argument('--revisor', choices=('Standards', 'Spec'))
    opening.add_argument('--base')
    opening.add_argument('--fim')
    opening.add_argument('--harness', choices=HARNESSES,
                         help='codex ou claude; padrão: Harness dos executores no Dispatch, senão codex')
    opening.add_argument('--modelo', help='modelo do executor; padrão: Modelo dos executores no Dispatch')
    listing = actions.add_parser('listar')
    listing.add_argument('--grupo')
    closing = actions.add_parser('fechar')
    closing.add_argument('--issue',type=int,required=True)
    closing.add_argument('--copia',required=True)
    closing.add_argument('--comentario',required=True)
    checking = actions.add_parser('checar')
    for flag in ('grupo','ticket','resumo'):checking.add_argument('--'+flag,required=True)
    checking.add_argument('--etapa',type=int,choices=(1,2,3),required=True)
    unblocking = actions.add_parser('desbloquear')
    for flag in ('grupo','ticket'):unblocking.add_argument('--'+flag,required=True)
    asking = actions.add_parser('perguntar')
    asking.add_argument('--tarefa','--ticket',dest='ticket',required=True,help='UUID, chave do grupo, título inequívoco ou atalho Tn')
    asking.add_argument('--duvida',required=True)
    answered = actions.add_parser('responder')
    answered.add_argument('--tarefa','--ticket',dest='ticket',required=True,help='Mesma identidade usada para perguntar')
    ending = actions.add_parser('encerrar')
    ending.add_argument('--concluida',action='append',default=[],metavar='TAREFA|EVIDÊNCIA')
    ending.add_argument('--bloqueada',action='append',default=[],metavar='TAREFA|MOTIVO|PRÓXIMO PASSO')
    for sub in (asking,answered,ending):sub.add_argument('--grupo',required=True)
    for sub in (opening,listing,closing,checking,unblocking,asking,answered,ending):sub.add_argument('--repo',type=Path,required=True)
    args = parser.parse_args(argv)
    try:
        if args.action == 'abrir':
            result = open_executor(args.repo,ticket=args.ticket,group=args.grupo,leader=args.lider,
                                   workspace=args.workspace,leva=args.leva,acceptance=args.aceite,spec=args.spec,
                                   dependencies=args.depende,capacity=args.capacidade,session=args.session,
                                   review_axis=args.revisor,review_base=args.base,review_head=args.fim,
                                   harness=args.harness,model=args.modelo)
        elif args.action == 'checar':
            result = record_check(args.repo,group=args.grupo,ticket=args.ticket,step=args.etapa,summary=args.resumo)
        elif args.action == 'desbloquear':
            result = unblock(args.repo,group=args.grupo,ticket=args.ticket)
        elif args.action in ('perguntar','responder','encerrar'):
            from .progress_notices import update
            result = update(args.repo,args.grupo,args.action,ticket=getattr(args,'ticket',None),
                            question=getattr(args,'duvida',None),completed=getattr(args,'concluida',()),
                            blocked=getattr(args,'bloqueada',()))
        elif args.action == 'listar':result = executors(args.repo,args.grupo)
        else:result = close_issue(args.repo,issue=args.issue,copy=args.copia,comment=args.comentario)
        print(json.dumps(result,ensure_ascii=False,indent=2)); return 0
    except (RuntimeError,OSError,ValueError,KeyError) as error:
        print('Watchdog kit: '+str(error),file=sys.stderr); return 1
