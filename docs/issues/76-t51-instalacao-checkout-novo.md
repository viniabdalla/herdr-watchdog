---
number: 76
title: "T51: Run the installed Watchdog from a checkout with the new behavior"
state: open
labels: ["ready-for-human"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/76
blocked_by: [69, 70, 71]
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

The Herdr plugin and the `watchdog` launcher installed on Vini's machine run a legacy folder on the main branch, without this behavior. Taking the integration to the main branch is a one-way door and is Vini's decision; after it, the plugin and the launcher are installed from the canonical project folder and checked in real use.

## Acceptance criteria

- [ ] Vini has decided how the integration reaches the main branch. No agent merges into main or pushes.
- [ ] The Herdr plugin root and the `watchdog` launcher point at the canonical project checkout, not at the legacy folder.
- [ ] The leader panes that were stalled before the change show no stuck delivery, and their old records are in the archive folder.
- [ ] A Despachar from the installed Tasks to a Claude leader, with a long meta, arrives and is consumed, and the group records the meta.
