"""Watchdog conversation identity and transcript project discovery."""
import importlib
from pathlib import Path
from functools import lru_cache


class ChoiceRequired(RuntimeError):
    def __init__(self, choices):
        super().__init__('Choose the conversation to watch')
        self.choices = choices


def select(candidates, *, pane=None, session=None, thread=None, repo=None, errors=()):
    selected = list(candidates)
    if pane:
        selected = [b for b in selected if b.pane == pane]
    identity = session or (thread if not pane else None)
    if identity:
        selected = [b for b in selected if b.session == identity]
    if not selected:
        detail = f' Project paths compared: requested {repo}.' if repo is not None else ''
        if errors:
            detail += ' ' + '; '.join(errors)
        raise RuntimeError('No verified conversation matches.' + detail)
    if len(selected) != 1:
        raise ChoiceRequired(selected)
    return selected[0]


@lru_cache(maxsize=1)
def engine():
    return importlib.import_module("watchdog_app.portable_runtime")


def discover(repo):
    runtime = engine()
    candidates, errors = runtime.candidates()
    root = runtime.project_root(repo)
    project_for_candidate = runtime.binding_project
    selected, compared = [], []
    for binding in candidates:
        project = project_for_candidate(binding)
        if project is not None:
            compared.append(str(project))
            if same_project(project, root):
                selected.append(binding)
    if candidates and not selected:
        errors = list(errors) + ['Project paths compared: requested ' + str(root)
                                 + '; conversations ' + ', '.join(compared or ['unknown']) + '.']
    return selected, errors


def same_project(left, right):
    """Compare directory identity, including bind mounts; retain unavailable path equality."""
    try:
        return Path(left).samefile(right)
    except OSError:
        return Path(left).resolve() == Path(right).resolve()


def project_for(binding):
    return engine().binding_project(binding)


def verify(binding):
    try:
        return engine().verify(binding)
    except RuntimeError as error:
        raise RuntimeError('Conversation identity changed or is unavailable. Reopen Watchdog '
                           'and select the conversation again. Watchdog identity detail: ' + str(error)) from error
