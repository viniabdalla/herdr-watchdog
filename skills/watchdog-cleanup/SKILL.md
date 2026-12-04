---
name: watchdog-cleanup
description: Use when Vini asks to clean finished executor or review tabs from a Watchdog workspace, opening the panel where he selects FECHAR and confirms.
---

# Watchdog cleanup

Open the tab cleanup panel. Vini chooses and confirms in the panel; opening it
never authorizes the agent to close tabs directly. Clean Sessions is a separate
feature that transfers leadership.

Requires Herdr: `test "${HERDR_ENV:-}" = 1`. If it fails, report that and stop.

## Find the installed checkout

The skill is bundled in `skills/watchdog-cleanup` and installed as a link, like
`watchdog-setup`. Resolve the actual SKILL.md path supplied when loading this
skill, then go up from its directory by two levels to the Watchdog checkout.
For the shared Codex skill location:

```bash
W="$(cd "$(dirname "$(readlink -f ~/.agents/skills/watchdog-cleanup/SKILL.md)")/../.." && pwd)"
```

For another harness, resolve its installed skill link instead. Run commands from
that checkout; never use an archived branch or a hard-coded legacy clone.

## Choose the workspace and open the panel

If Vini did not name the workspace, list them and ask which one:

```bash
herdr workspace list | jq -r '.result.workspaces[]|[.workspace_id,.label,.tab_count]|@tsv'
```

Open the selected workspace's panel using the installed runtime:

```bash
"$W/.watchdog-runtime/bin/python" "$W/watchdog" tab-cleanup abrir <WS>
```

On Windows use `.watchdog-runtime/Scripts/python.exe`. The Herdr action
"Watchdog: limpar tabs terminadas" opens the same panel for the current workspace.
Report that it is open, then stop so Vini can choose.

- `[ FECHAR ]` offers the clicked tab, or the whole selection if it was selected.
- Space or `[ ]` selects; `a` selects all; `c` offers selected tabs; `r` refreshes;
  `q` exits. Closing requires the confirmation dialog's Fechar action.
- MANTER protects the leader, the caller, base-project panels/shells and agents
  working or blocked. REVISAR covers dirty or unmerged worktrees and has no close
  button. FECHAR covers finished tabs with clean, merged worktrees.
- Each approved tab is revalidated before closing. Its last 200 pane lines are
  saved under `~/.local/state/herdr-watchdog/tab-cleanups/limpeza-<WS>-<date>/`
  (or `WATCHDOG_STATE_DIR/tab-cleanups`). Worktrees and branches stay in place.

For a read-only plan, use the same runtime and launcher with
`tab-cleanup plano <WS> --json`.

## Direct apply

Only when Vini explicitly requests closing without the panel and approves the
exact tab list, run the same runtime and launcher with
`tab-cleanup aplicar <WS> --tabs <tab1>,<tab2>`.

Worktree or branch removal is outside this skill. If requested separately, show
that list first and remove only merged, clean entries without force.
