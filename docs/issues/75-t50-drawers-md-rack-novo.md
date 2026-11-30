---
number: 75
title: "T50: Update DRAWERS.md to the new rack and quiet The Drawer's list"
state: open
labels: ["ready-for-agent"]
url: https://github.com/viniabdalla/herdr-watchdog/issues/75
blocked_by: [73, 74]
updated: 2026-11-30
---

## Parent

#66 (local copy `docs/issues/66-despacho-sem-bloqueio-compositor-vazio-vinculo-pane.md`). Architecture: `DRAWERS.md`.

## What to build

DRAWERS.md describes the rack as it is after T43 to T49, and The Drawer's adequacy list shows only what is really missing. No code changes.

## Acceptance criteria

- [ ] The sheets of Base, Identity, Entrega, Despacho and the panels describe the new behavior in `Segredo`, `Frente`, `Usa`, `Nunca faz` and the A/B tests; the sections on wires to cut and red flags no longer cite what was removed.
- [ ] The Frozen and Outside drawers declare their real `Usa`.
- [ ] Test files are mapped to their owner drawers, so they leave the tray.
- [ ] `drawer check` exits 0, and `drawer gaps` lists no tray entry for a test file and no wire for a use that the two Python drawers declare.
- [ ] GLOSSARY.md gains the term "Entrega parada"; the Vínculo entry is unchanged.
- [ ] The README describes the link by pane, held deliveries and "Trocar líder".
- [ ] Both mandatory Python suites still pass: `env -u WATCHDOG_FULL_CONTROLS python3 -m unittest discover -s tests` and `WATCHDOG_FULL_CONTROLS=1 python3 -m unittest discover -s tests`. The Rust workspace check script passes.
