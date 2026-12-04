Ledger record (mandatory before pronto):
- Run the project's ledger command, sending one JSON record on stdin: `{{command}}`.
- Use exactly these fields: `task_id`, `agent`, `task`, `model`, `status`.
  Generate one UUID for `task_id` and keep it across retries. Use agent `{{agent}}`
  and your own model, `{{model}}`. Set status to `concluido`, `parcial` or `falhou`.
- Start `task` with `{{prefix}}` and append a one-line summary.
- Check the output contains `"ok": true` and `"verified": true`.
  The pronto summary must say the ledger record was made, or why it failed.
- A BLOQUEIO that ends this task without delivery also records it, as `parcial`
  or `falhou`, using the same UUID. Report any recording failure to the leader.
