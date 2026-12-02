<!-- Model: section that `watchdog setup` adds to docs/agents/issue-tracker.md when no section about docs/issues/ exists. -->

## Local copy in `docs/issues/`

GitHub is the source of truth. Every issue has a copy in `docs/issues/<number>-<slug>.md`, with a YAML header
(`number`, `title`, `state`, `labels`, `url`, `blocked_by`, `updated`) and the issue body.

- When you create, edit, label, comment on or close an issue, update the copy in the same operation.
- Comments go at the end of the copy, under `## Comments`, with date and author.
- If they diverge, GitHub wins: rebuild the copy with `gh issue view <n> --json number,title,body,labels,state,comments,url`.
- The copy goes in the next commit, with the related work. The Watchdog kit points executors at these copies.
