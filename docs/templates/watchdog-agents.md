<!-- Model: section that `watchdog setup` adds to AGENTS.md, before ## Dispatch. Text approved by Vini on 2026-12-02. -->

## Watchdog

This project is managed with Watchdog tasks in TODO.md.

Inside Herdr (HERDR_PANE_ID is set): the leader session linked to the panel
orchestrates. One executor per dispatched task, opened with `watchdog kit`.
Do not implement dispatched tasks with in-session subagents.

Outside Herdr: work normally. Give each whole ticket or issue to a subagent,
with pointers (issue, spec, GLOSSARY.md) instead of pasted context, and its
own worktree if it edits code. Do small changes directly. Check the diff and
the tests before accepting a subagent's result.

In both cases only the main agent edits TODO.md.
