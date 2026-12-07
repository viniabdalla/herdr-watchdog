---
number: 96
title: "T69: A project reached by two paths still finds its leader"
state: closed
labels: ["bug", "ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/96
blocked_by: []
updated: 2026-12-07
---

## What to build

Watchdog recognises a conversation whose project folder is reached through a different path to the same directory.

Seen on 2026-12-07: `watchdog` in the herdr-master leader pane (wR:p4) says "No verified conversation matches". The leader wR:p1 (Claude) started in `/run/media/tropico/KINGSTON240/nextcloud/00-workspaces/01-projects/herdr-master`; Watchdog looks for `/mnt/nextcloud/00-workspaces/01-projects/herdr-master`. Both are the same folder on `/dev/sda1` (`/mnt/nextcloud` is a bind of its `/nextcloud`). `repository_sessions` compares resolved path text, so the leader is dropped. Every panel bound to such a leader then rescans all processes on every check (the cost measured in #94).

Behavior wanted:
- Project comparison treats two paths as the same project when they name the same directory (same device and inode of the git top-level), in Python and Rust (`identidade/src/repository.rs`).
- Messages that say no conversation matches name the paths compared, not `left-undone list`.

## Acceptance criteria

- [ ] A test with one repository reached by two paths (a bind mount or symlink-free alias in a temp dir) finds the leader from either path, Python and Rust.
- [ ] On this machine, `watchdog` in wR:p4 recognises wR:p1 (manual check by the leader).
- [ ] The executor tests of the Dispatch section pass.

## Does not change

Session verification itself (pane, terminal, harness, session id), and the per-project filters of other commands.

Drawer: Identidade.


## Comentários

### 2026-12-07T18:31:55Z · viniabdalla

T69 concluído: commit c99c137 (merge 75d961b em drawers), testes: cargo build/test OK; gate Python da leva verde salvo 1 falha anterior à leva (test_artifacts_plugin_port); 5 suítes FULL_CONTROLS OK. Comparação de projeto por device/inode em Python e Rust; teste com bind mount privado nos dois sentidos. Checagem manual: `watchdog list` da dev a partir do wR:p4 (caminho /mnt/nextcloud) reconhece o líder wR:p1 (Claude), em Python e Rust; a main instalada não reconhecia.
