# Claude and Codex composers: captures and send sequence (T42, #67)

Research for spec #66. Real panes, created and closed by the ticket, on 2026-11-30: Claude Code 2.1.319,
Codex 0.167.0, Herdr 0.9.1. Fixtures: `tests/fixtures/composer/` (index and expected answers in
`manifest.json`; test: `tests/test_composer_captures.py`, which serves each one through the Herdr double
with `HerdrDouble.set_raw_screen`). Captures hold no session ID, account or home path: the repository is public.
Counts below are measured trials, not guesses; where a number is small it says so.

## Expected answer to "is the composer empty?"

`empty` = safe to paste. `busy` = someone or something owns the composer. `unknown` counts as busy (spec #66).

| Capture | Claude | Codex |
|---|---|---|
| empty composer | **empty** (dim hint, see below) | **empty** (dim placeholder) |
| person's draft | busy | busy |
| long text wrapped over rows | busy (continuation rows indented, no `❯`) | busy |
| `[Pasted text #N +M lines]` | busy | busy (Codex showed the lines inline) |
| slash command, menu open | busy | busy |
| permission dialog | unknown | unknown |
| folder-trust screen | unknown | no such state: Codex 0.167 shows no folder-trust screen, it starts straight at the composer |
| pane too short for the composer | unknown (top rule cut) | unknown (only prompt row and footer) |
| agent working, composer empty | **empty** | **empty** |
| working, a notice already sent | **empty** (message queued above) | **empty** (message in the transcript) |

## What a reader must know (for T43)

1. **Claude's empty composer is not blank.** Idle it shows a hint (`Try "…"`); after a finished turn it shows a
   suggested prompt; while working with a queued message it shows `Press up to edit queued messages`. In a text read
   these are indistinguishable from a draft. The suggested prompt is SGR 2 (dim) in ANSI (`claude-ghost.ansi`);
   the `Press up…` hint was seen only as text. Codex shows `Ask Codex to do anything`, also dim. Decide emptiness
   from an ANSI read; a text read alone cannot answer `empty` for these states.
2. **Menu and dialog rows look like composer rows.** Codex menu rows and the selected row of its permission
   dialog start with the same `›` as the composer. The composer is the `›` row directly above the model/footer line
   (`GPT-… · Context …`); a `›` row without that footer is a dialog or menu. Claude's composer sits between two
   rules, followed by a status line.
3. The prompt marker is followed by a no-break space (`❯\xa0`). Codex idle screens have animated braille dots
   around the composer; ignore them. A Claude plugin panel can add a right-hand `│` column to rows.
4. `/status` in Codex prints the session ID; it was used only to probe consumption and never captured.

## The slash-command-read-as-empty case (spec #66, Problem Statement): reproduced

Right after `herdr pane send-text` returns, a read can still show the screen from before the paste. In 4 of 4
Claude trials with `/copy`, the composer read as empty for 15–20 ms and showed `/copy` with the menu at 43–85 ms.
An 80-line paste behaved the same (empty at 10 ms, text at 40 ms). A reader that treats "empty" as "consumed", or
as "free to paste", inside the first ~100 ms after a paste is wrong. Cause: render delay, not a Claude quirk.
Rule for T43: never read the composer sooner than the pause below after pasting.

## Measurements

Idle Claude:
- text and Enter in one call (`pane run`): submitted (a 480-character wrapped text, 1 trial; a short text, 1 trial).
- paste, pause, Enter as separate calls: pause 0, 0.1, 0.3 and 1 s all submitted (4/4); `/copy` with pause 0,
  0.05 and 0.3 s: 9/9 consumed. An 80-line paste with Enter at 0 and 0.3 s: both submitted.
- composer empty again 40–160 ms after Enter.

Idle Codex:
- `pane run`: 5/5 consumed (plus 2 plain messages).
- separate calls, Enter immediately after the paste: **0/5 consumed**. The text stays in the composer (Codex
  treats a fast burst as a paste and the Enter does not submit it). With pause 0.1, 0.3 and 1 s: 5/5 each.
- after a swallowed Enter, one more Enter consumed it (3/3).
- once, a paste that arrived in the last moments of a turn lost its first characters (the message became
  `, no tools`). One occurrence, not reproduced in 7 later pastes; the sequence below avoids it by waiting
  for an empty composer before pasting.
- composer consumed 0.4–1.1 s after Enter.

Enter on an empty composer: nothing happens, in Claude (idle and working) and Codex (idle). It is safe as a retry.

Working agent:
- Claude: text and Enter queues the message, in a single call and in separate calls (both seen answered after the
  turn). Screen: the message above the composer with `ctrl+enter to send now`, the composer shows the dim hint
  `Press up to edit queued messages`. Empty Enter changed nothing.
- Codex: text and Enter (single call, and paste + 0.3 s + Enter) enters the running turn: the message appears as a
  `›` line in the transcript at once, the composer is back to the placeholder, and it was answered within the turn.
  A second Enter did nothing. **Tab was not needed** for a plain notice in 2 trials (one with Tab, one without, both
  answered). The only working state tested was a shell command running in a background terminal; a Codex blocked
  differently was not tried (weekly quota at 4%).

Also seen: Ctrl+C on an empty Codex composer exits Codex. Never send it to a pane that is not ours.

## Recommended send sequence (T43)

1. Under the pane lock, confirm the pane exists and runs Claude or Codex.
2. Read the screen as ANSI; wait until the answer is `empty` (poll every 500 ms). `busy` and `unknown` wait.
3. `pane send-text <pane> <text>` (one call, text as is). Do not read the composer yet.
4. Pause **300 ms**.
5. `pane send-keys <pane> Enter`.
6. Poll every 250 ms for up to 1.5 s; the delivery is consumed at the first `empty` read taken at least 400 ms after
   Enter (the paste is rendered by then, so an empty read is real).
7. Still not empty: Enter again, at most **2 retries**, each followed by the same 1.5 s wait. Enter on an empty
   composer is harmless, so a retry that races the consumption does no damage.
8. Still not empty: park the delivery (spec #66); type nothing else into the pane.

Why separate calls and not `pane run`: both worked, but Codex needs the pause when the calls are separate and a
single call gives no place to check that the paste rendered. The 300 ms pause is 3x the smallest pause that
worked for Codex (0.1 s) and 3.5x the slowest paste render seen (85 ms). Do not use Tab for a plain notice to a working
Codex with Codex 0.167; keep the rule out of the sequence unless a later Codex version needs it.
