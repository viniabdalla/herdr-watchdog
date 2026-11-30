---
number: 68
title: "T43: Deliver by asking only whether the composer is empty"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/68
blocked_by: [67]
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

`watchdog aviso` to a Claude or Codex leader, and every send from Tasks (Despachar, Implementar aqui, Verify Leader, the skill buttons), follow one sequence: pane lock, the pane exists and hosts Claude or Codex, wait for an empty composer, paste, Enter, consumed when the composer is empty again, repeat Enter a small number of times, otherwise the delivery is held. Nothing compares the screen with the sent text, and the uncertain state no longer exists. Python and Rust change together.

## Acceptance criteria

- [ ] With the Herdr double serving each of the four screens that stalled (long wrapped text, non-breaking space after the prompt marker, `[Pasted text #N]`, slash command read as empty), the delivery ends consumed.
- [ ] With a person's draft in the composer, nothing is pasted until it is empty; after 30 seconds the command exits with code 2, the delivery continues in the background and exactly one copy arrives.
- [ ] A screen answered as unknown receives no paste.
- [ ] When the text stays in the composer after the Enter retries, the delivery becomes held and needs no command: when the composer becomes empty it closes as consumed and the confirm callback runs, so the meta is written to the group (bug #32, criteria 1 and 2).
- [ ] No delivery is pasted twice in any path, and two deliveries to the same pane arrive in the order they were requested.
- [ ] A send is refused only when the pane no longer exists or hosts neither Claude nor Codex, with one clear sentence, and its record ends as failed, not waiting. The Entrega takes a pane as destination and no longer checks session, terminal, account or process.
- [ ] What each harness shows in its composer is read in one module that answers empty, busy or unknown; unknown counts as busy.
- [ ] No code path compares the screen text with the sent text, and no record is written in an uncertain state.
- [ ] Records left by older versions in uncertain or stalled states are archived on first run into their own folder in the Watchdog state, with no resend and no typing into any pane.
- [ ] The key sent per harness follows the T42 findings note.
- [ ] The pane-lock interoperability test between Python and Rust passes unchanged.
- [ ] The parity suite runs the same black-box tests with `WATCHDOG_BIN` pointing at the current Python and at the Rust binary, and both produce the same stdout, stderr, exit codes, state files and Herdr-double calls for every behavior this ticket changes.
- [ ] The architecture test passes: no crate depends on a crate in its own layer or above (DRAWERS.md, section 1).
- [ ] Tests that pin behavior cite the line of spec #66 or `docs/dispatch.md` that requires it.
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script passes.
