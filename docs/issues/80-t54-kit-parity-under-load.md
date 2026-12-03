---
number: 80
title: "T54: Kit parity tests stable under load"
state: closed
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/80
blocked_by: []
updated: 2026-12-03
---

## Parent

#78

## What to build

The kit parity tests give the same result when the machine is busy. Today `test_open_creates_worktree_branch_tab_and_pane_and_delivers_the_contract`, `test_list_all_and_by_group` and `test_no_push_and_no_text_typed_into_a_pane_ever` sometimes fail because the agent is polled a different number of times before it reads as ready (seen even with Python compared to itself). See spec #78, Implementation Decisions (Kit parity flake).

## Acceptance criteria

- [ ] The Herdr double answers the agent as ready on the first poll in these scenarios, or the comparison ignores the count of repeated identical read-only polls while keeping order and every mutation.
- [ ] The kit parity tests pass 10 times in a row in both modes while a CPU load helper (several busy processes) runs.
- [ ] No test loses an assertion about mutations, deliveries or files.
- [ ] Both mandatory suites and `rust/check.sh` pass.

## Blocked by

None (can start immediately).


## Comentários

### 2026-12-03T03:51:23Z · viniabdalla

T54 concluído: commit 699eced, integrated in b27c587. Kit parity ignores repeated identical read-only polls; mutations and order still compared. Executor: 10x6 runs per mode under CPU load OK. Leader final run on drawers c4aecbf under the lock: default 1081 OK, full controls 1081 OK, rust/check.sh OK, release parity 175 OK.
