# Panel versions and staged updates

Open **Versões V** in Tasks, or run `watchdog versions manage` in a separate
terminal. `watchdog versions` lists running panel processes; `--json` exposes the
same inventory. Each row shows workspace, watched worktree, pane, panel role,
channel, commits behind, code checkout and binding file. A `?` behind count means
the running process predates revision registration, or its original branch no
longer contains the loaded revision; the current checkout hash is never passed
off as its loaded version.

1. Enter `exclude WORKSPACE` for any workspace to preserve. Workspaces running
   development checkouts are excluded automatically as well. Exclusions persist.
2. Enter `test WORKSPACE` to restart only that workspace's panels, keeping panes,
   original options and binding files. The target is the installed Watchdog.
3. Inspect the test panels. Enter `promote` to see the remaining workspace/panel
   list. Type the exact word `PROMOVER` to approve it; any other answer cancels.
   The test workspace and excluded workspaces are skipped. A changed target
   revision requires a new test.

The equivalent commands are `watchdog versions update-test --workspace WORKSPACE
--exclude EXCLUDED` and `watchdog versions promote`. Both accept `--target-root
/CHECKOUT` and `--session NAME`. For rollback, use an existing checkout of the
previous version as `--target-root`, test it, then promote that same checkout.
No branch, binary, binding or layout is rewritten by this command.

A restart refuses a process that has exited or a pane now occupied by another
command. If a panel fails to stop or its replacement does not appear, the update
stops and reports that pane; inspect it before trying again. Partial updates do
not establish a successful test. The command does not stop conversations or
executors and does not create missing panels. Inventory currently uses Linux
`/proc`, matching the rollout environment of issue #90.
