---
number: 78
title: "Spec: watchdog-dev works from a leftover panel shell; setup reports placeholders, path spelling, global launcher and stale templates; stable kit parity test"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/78
blocked_by: []
updated: 2026-12-02
---

## Problem Statement

Vini opens Watchdog panels by typing `watchdog-dev` in a project, and prepares new projects with `/watchdog-setup`. On 2026-12-02 both were harder than they should be:

- After a panel process ended, Vini typed `watchdog-dev` in the shell left in that panel's pane (the natural place). The launcher refused with "tasks pane is running another command; leaving it untouched", because the command running in the pane was the launcher itself. He had to open another tab and pass the full `--repo` path.
- The setup accepts placeholders such as `<modelo>` as if they were answers: `setup check` reports `current`, and the kit later fails with a misleading message (e.g. "Esforço dos executores inválido").
- The same project folder has three spellings (`~/nextcloud/...` is a symlink, `/mnt/nextcloud/...` and `/run/media/tropico/KINGSTON240/nextcloud/...` are two mounts of one partition). `project-instructions` refuses the symlink spelling, and whichever mount spelling was typed ends up in `Checkout de integração`.
- A project prepared with the current templates has a `## Triagem` section in TODO.md. The global `watchdog` (installed from main) rejects that file ("tarefa fora de seção de estado conhecida"), and nothing tells Vini why.
- The Rust binary compiles the templates in. When the templates change and the binary is not rebuilt, `watchdog-dev project-instructions` disagrees with the Python setup. This stopped the first `/watchdog-setup` run on tropic-labs (2026-12-01).
- For the developers: the kit parity test `test_open_creates_worktree_branch_tab_and_pane_and_delivers_the_contract` fails now and then when the machine is busy. Python and Rust poll the agent a different number of times before it reads as ready, so the recorded Herdr calls differ. It passes when run alone.

Evidence: `.watchdog/run/2026-12-02/setup-audit.md` (findings F5, F6, F7 and section 3 point 6) and Vini's screenshots of the-drawer (pane `w8:p0`) and tropic-labs (pane `wG:p6`).

## Solution

- Typing `watchdog-dev` in the shell left in a Watchdog panel's own pane just works: the launcher arranges the other panels and then becomes that panel in the same pane. No new tab, no `--repo`.
- `watchdog setup check` names every field still holding a template placeholder, and the kit names the unfilled field instead of a misleading validation error.
- The setup writes one spelling for the project path, `/mnt/nextcloud/00-workspaces/01-projects/<name>` when the folder is on that partition, and accepts a `--repo` given through `~/nextcloud` or `/run/media/...`.
- `watchdog setup check` warns when the `watchdog` on PATH cannot read the project's TODO.md, and says that `watchdog-dev` reads it.
- `watchdog-dev` warns, and refuses to write instruction files, when its compiled-in templates differ from the templates of the checkout it belongs to.
- The kit parity test gives the same result under load.

## User Stories

1. As Vini, I want to type `watchdog-dev` in the shell left in a dead Tasks pane, so that the panels come back where they were.
2. As Vini, I want the same for the Progress, Artifacts and Files panes, so that any leftover panel shell works.
3. As Vini, I want the launcher to keep the conversation link and layout of that project when it takes over its own pane, so that nothing else changes.
4. As Vini, I want the launcher still to refuse a panel pane that runs some other command, so that it never takes over a busy terminal.
5. As Vini, I want the launcher still to refuse a panel pane that was replaced by another terminal, so that it never writes into someone else's shell.
6. As Vini, I want no `--repo` when I run `watchdog-dev` inside the project folder, so that I do not type long paths.
7. As Vini, I want `watchdog setup check` to list each Dispatch field still holding `<...>`, so that I know what to fill.
8. As Vini, I want the TODO.md header placeholders (`<área>`, `<alta|média|baixa>`, `<uma linha sobre o projeto>`) reported the same way, so that a half-filled header does not pass.
9. As Vini, I want `watchdog kit abrir` to say "Dispatch field <name> still holds a placeholder", so that the error points at the cause.
10. As Vini, I want `--limits` and `--always-ask` options on the setup, so that `Limites` and `Sempre porta única` can be filled without editing by hand.
11. As Vini, I want `/watchdog-setup` to work when I start it from `~/nextcloud/...`, so that the symlink path is not an error.
12. As Vini, I want `Checkout de integração` always written with the `/mnt/nextcloud/...` spelling, so that every machine and session reads the same path.
13. As Vini, I want `project-instructions` to accept the same spellings as the setup, so that the two commands agree.
14. As Vini, I want `watchdog setup check` to tell me when the global `watchdog` cannot read this project's TODO.md, so that I know to use `watchdog-dev` until main has the new format.
15. As Vini, I want that warning not to fail the check, so that a prepared project still reads as current.
16. As Vini, I want `watchdog-dev` to warn when it was built from older templates than its checkout, so that I rebuild before preparing a project.
17. As Vini, I want `watchdog-dev project-instructions apply` and `watchdog setup apply` to refuse writing while that mismatch exists, so that a project never gets stale rules.
18. As a developer, I want the kit parity test to pass under load, so that a red suite always means a real difference.
19. As a developer, I want each new behavior covered at the `watchdog` CLI with the Herdr double, so that Python and Rust are held to the same result.
20. As the leader, I want these fixes delivered as small tickets, so that executors can run them in parallel.

## Implementation Decisions

- Launcher (Painéis UI drawer, Python and Rust): before treating a stored panel pane as busy, compare it with the pane the launcher runs in (`HERDR_PANE_ID`). When they match and the pane's foreground command is the launcher itself, mark that role "self": skip `pane run` for it, arrange the other panels as usual, save the state, then replace the launcher process with that panel's command (exec) in the same pane. Refusals for a busy pane running another command, and for a replaced terminal, stay as they are.
- The binding lookup when no `--repo` is given keeps using the current folder, so the leftover panel shell (whose cwd is the project) needs no argument.
- Setup (Python only; `setup` is forwarded to Python): `check` scans the files it manages for the exact placeholders of the templates and reports each one by field name; a placeholder makes `check` exit non-zero. New options `--limits` and `--always-ask` fill `Limites` and `Sempre porta única`.
- Kit (Despacho drawer, Python and Rust): when a Dispatch value still holds `<...>`, the error names the field and says it is a placeholder, before any other validation of that value.
- Path spelling: one function maps a project path to its canonical spelling: resolve symlinks, and when the result is under `/run/media/tropico/KINGSTON240/nextcloud/`, rewrite that prefix to `/mnt/nextcloud/` if that path exists and is the same directory (same device and inode). The setup and `project-instructions` both use it; `project-instructions` stops refusing a symlinked project path that resolves to a canonical folder, while symlinked instruction directories inside the project stay refused.
- Global-launcher warning: `setup check` runs `watchdog todo validate --repo <project>` with the `watchdog` found on PATH (skipped when that is the same program); a failure becomes a warning line naming the global launcher and `watchdog-dev`. It never changes the exit status.
- Template guard: the Rust binary records a digest of the templates it compiled in. On start of `project-instructions` and of the forwarded `setup apply`, `watchdog-dev` compares it with the digest of the templates in its checkout; on mismatch it prints "templates changed since this binary was built; rebuild watchdog-dev" and refuses `apply` (preview and check still run, with the warning).
- Kit parity flake: the Herdr double answers the agent as ready on the first poll for the open-and-deliver scenario, and the parity comparison ignores the count of repeated identical read-only polls, keeping order and every mutation.

## Testing Decisions

- Good tests drive the `watchdog` CLI with the Herdr double on PATH and compare stdout, stderr, exit code, state files and recorded Herdr calls between the Python reference and the Rust binary (spec #49, Testing Decisions). They never call private functions of either port.
- Launcher: in the launcher parity tests, open layout 4, end the Tasks panel process so its pane holds a shell, then run the launcher with `HERDR_PANE_ID` set to that pane and the foreground command reported as the launcher. Expect exit 0, no new terminal for Tasks, the other panels running, and the process exec'ing the Tasks panel. Prior art: the closed-panel and replaced-panel launcher parity tests (2026-12-02).
- Setup: `tests/test_project_setup.py` style, through `project_setup.main`: placeholders reported by name and non-zero exit; `--limits`/`--always-ask` filled; `--repo` through a symlink and through a second mount spelling (a bind or a temp symlink pair in the test) gives the canonical spelling in `Checkout de integração`.
- Global-launcher warning: a fake `watchdog` on PATH that rejects the TODO gives a warning and exit 0.
- Template guard: a Rust test builds the digest from a modified copy of the templates and checks that `apply` refuses and `check` warns.
- Kit: the existing kit parity test, run under a CPU load helper (several busy processes) 10 times, passes every time.
- Both mandatory suites and `rust/check.sh` pass on the integration checkout.

## Out of Scope

- Merging `drawers` into main and replacing the installed skill copies with links: Vini's decision (audit fix 4, T51).
- English templates and Dispatch label aliases (audit fix 9, F8).
- Whether the managed TODO block stays at all (audit F4).
- Any change to how panels look or what they show.

## Further Notes

- Already fixed on 2026-12-02 and not part of this spec: a panel pane closed by hand is opened again instead of stopping the launcher (`fix/closed-panel`), and the one-step setup with the Watchdog statement (`fix/setup-one-step`).
- Vini's words on the launcher (2026-12-02): "do you get it is too damn complicated?" The measure of done for story 1 is that typing `watchdog-dev` in the pane where the panel was is enough.
