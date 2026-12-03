---
number: 83
title: "T58: watchdog-dev refuses to write instructions from stale templates"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/83
blocked_by: []
updated: 2026-12-03
---

## Parent

#78

## What to build

`watchdog-dev` never writes instruction files from stale templates. The Rust binary records a digest of the templates it compiled in; `project-instructions` and the forwarded `setup apply` compare it with the templates of the binary's checkout. On mismatch they print "templates changed since this binary was built; rebuild watchdog-dev" and refuse `apply`; preview and check still run with the warning. See spec #78 (audit section 3 point 6, the tropic-labs failure of 2026-12-01).

## Acceptance criteria

- [ ] A Rust test with a modified copy of the templates: `apply` refuses with the message and writes nothing; `check` and `preview` warn and run.
- [ ] With matching templates nothing changes (existing parity tests green).
- [ ] Both mandatory suites and `rust/check.sh` pass.

## Blocked by

None (can start immediately).


## Comentários

### 2026-12-03T03:51:33Z · viniabdalla

T58 concluído: commit c1a476d, integrated in c4aecbf. Build-time template digest; stale apply refuses before writing, check and preview warn. Leader final run on drawers c4aecbf under the lock: default 1081 OK, full controls 1081 OK, rust/check.sh OK, release parity 175 OK.
