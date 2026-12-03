---
number: 82
title: "T56: One spelling for the project path in setup and project-instructions"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/82
blocked_by: []
updated: 2026-12-03
---

## Parent

#78

## What to build

One spelling for a project path. `watchdog setup` and `watchdog project-instructions` accept `--repo` given through the `~/nextcloud` symlink or the `/run/media/tropico/KINGSTON240/nextcloud/...` mount, and always write `/mnt/nextcloud/00-workspaces/01-projects/<name>` (in `Checkout de integração`) when it is the same folder. Symlinked instruction directories inside the project stay refused. See spec #78, Implementation Decisions (Path spelling) and audit F6.

## Acceptance criteria

- [ ] A setup run with `--repo` through a symlink writes the resolved canonical path and does not fail.
- [ ] A setup run with the second mount spelling writes the `/mnt/nextcloud` spelling when both are the same directory (device and inode); otherwise the given path is kept.
- [ ] `project-instructions preview` through a symlinked project path works and gives the same output from Python and Rust (parity test); a symlinked `docs/agents` is still refused.
- [ ] Both mandatory suites and `rust/check.sh` pass.

## Blocked by

None (can start immediately).


## Comentários

### 2026-12-03T03:51:28Z · viniabdalla

T56 concluído: commit 064f8d2, integrated in a557f43. One canonical project path for setup and instructions; /mnt/nextcloud only for the same device and inode. Leader final run on drawers c4aecbf under the lock: default 1081 OK, full controls 1081 OK, rust/check.sh OK, release parity 175 OK.
