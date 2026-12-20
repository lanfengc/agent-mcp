---
name: agent-desktop
tags: computer-use, desktop-automation, accessibility, ai-agent, gui-automation, cli
requirements:
  - agent-desktop
description: >
  Operate Windows desktop apps through native accessibility trees with
  agent-desktop. Use for desktop GUI tasks: observe controls, click,
  edit fields, navigate menus, manage windows, launch apps, or read notifications.
---

# agent-desktop

## Critical: headless only by default

Every operation runs headless, which is the default. Add `--headed` only when the
user explicitly asked for a visible, foreground, or physical operation.
Some operations exist only in headed mode and return `POLICY_DENIED` headless.
Then stop and tell the user which operation needs headed mode. Never add
`--headed` on your own; never switch to headed mode to recover from a headless failure,
even if an error suggestion proposes it.

`close-app --force` discards unsaved work. Use it only when the user accepts losing unsaved work.
A recovery suggestion or a fresh-launch requirement does not supply that consent.

## First run

Run `agent-desktop status` to check permissions and `supported_surfaces`.
If `state_root_privacy.ok` is false, tell the user the path and the fix that `status` reports;
do not change permissions or delete saved state on your own.
If setup blocks the task, read `agent-desktop skills get platform`:

- Windows needs an interactive desktop session and sufficient integrity for the target.

Use `agent-desktop <command> --help` for syntax and `agent-desktop version` to match the binary to the skill.
Permission requests run in a bounded isolated helper. Ask the user before opening
permission prompts or a visible setup guide.

## Observe, act, verify

For one known window, call `desktop_observe` with `window_id`. The CLI equivalent is
`agent-desktop snapshot --window-id W --observe auto --compact`. Prefer a qualified
ref from the returned tree. If the window exposes too little, auto tries local
OCR and then returns an image to the caller. Use mode `tree` to exclude pixels.
Treat `blank_suspected: true` as a reason to stop and check the window.

For known steps in that window, call `desktop_act` with `window_id` and `steps`.
Each step takes `command` and `args`. For example, use `set-value` with `ref_id`
and `value`, followed by `wait` with `element`, `predicate: "value"` and `value`.
Read `summary.satisfied_waits` and the step results. On failure inspect
`error.details.results` before proceeding. Earlier actions can have taken effect.

1. Observe with `agent-desktop snapshot -i --app "<app>"`. In a large window,
   take a skeleton and drill the relevant container with `--root`.
   Omit `-i` when you need static labels to distinguish rows.
2. Act on a qualified ref from that observation. Prefer a semantic ref action
   over coordinates, and `check` or `uncheck` over `toggle` or `click`: they verify the state.
3. Verify the requested outcome with an independent read: a fresh snapshot
   or a condition-based `wait`. Wait with `wait`, never a fixed sleep
   or a duration-only wait. A field value alone does not prove an application
   committed a change or saved a file.
4. On an error, branch on `error.code` and `error.disposition`, retry only when
   `disposition.retry` is `safe`, and follow `recovery.strategy`.
   Recovery guidance never overrides the headless rule.

`get` can fall back to saved values, names, bounds, or states, and `is` can use saved states.
Only `get` bounds report `live`; use a fresh snapshot for post-action proof.

Fast path: one observation, then one call per step. These forms cover most tasks;
replace `<...>` with values from real output and use `--help` only for anything else.

```bash
agent-desktop launch <program>                 # data.window means a window is ready; without it, wait --window
agent-desktop snapshot -i --app "<app>"        # interactive elements with refs
agent-desktop find --app "<app>" --role button --name "<label>"   # matching elements with refs, no full tree
agent-desktop click '@s8f3k2p9:e12' --wait-for "<role>:<text>"   # act, then return the snapshot showing the result
agent-desktop set-value '@s8f3k2p9:e4' "<text>"  # replaces the whole value; the headless route
agent-desktop type '@s8f3k2p9:e4' "<text>"       # inserts text at the caret and keeps the rest
agent-desktop get '@s8f3k2p9:e4' --property value
agent-desktop close-app "<app>"                # a save prompt keeps the app open; see --force below
```

If an action reports `data.surfaces`, inspect the overlay before acting on the window behind it. A menu, sheet, or alert needs its own surface observation.
`data.details.surfaces: "not_read"` means that read failed, so run `list-surfaces` before assuming no overlay opened.
Attached selector waits usually observe the parent window, not a separate popup.
A gone match cannot prove that popup closed, and matching text elsewhere can satisfy an appearance wait.
Use `launch` with a program name or path accepted by the platform. A running
process or a launch result without `window` does not prove a window is ready.
`launch <program> --cdp [<port>]` opens a loopback DevTools port on a fresh Chromium-based process and returns `data.cdp`; a running app returns `ACTION_FAILED`. A `cdp_endpoint_unavailable` error can leave the launched process running. Check its identity before closing it.
agent-desktop never talks to the port: hand it to a CDP client. While the port is open, any local process can control the app's web contents, including processes of other accounts on the same machine, because the DevTools port has no authentication.
Request `--cdp` only for the step that needs it. `close-app` ends the exposure. `launch` returns when a window is seen, when the launched process and everything it started have exited without one, or at the timeout. A launcher that hands its work to another process ends the wait with `delivered_unverified`, no `window` and a `suggestion` that points at `list-windows`. By default `launch` attaches to a running instance and sends nothing. An attached result carries the pid of an instance this call did not start; never close it as your own. `--no-attach` returns `ACTION_FAILED`, `not_delivered`, with the running pids when an instance already runs. `--arg` values that start with `-` need `--arg=<value>`. A launch with arguments never attaches silently: Windows starts the program so it can forward them. A graceful `close-app` can time out on a save prompt. Check `details.cause` for `dialog_pending` and inspect `details.sheets`. Answer the prompt or use `--force` when the user accepts losing unsaved work. An unconfirmed window focus is `ACTION_FAILED` with `check: window_active`, `not_delivered`; bring the window forward and retry when foreground access is authorized. Read the Windows platform skill for the available background key routes.

## Workflows

- Use `list-apps` to identify the process and `list-windows` to choose its window. For a tree or menu, prefer `expand` and `collapse` to repeated clicks. Use `double-click` or `triple-click` only when the application needs that gesture.
- Fewer round trips: when you already know the next steps, send them in one `batch`,
  for example `agent-desktop batch '[{"command":"click","args":{"ref_id":"@s8f3k2p9:e5"}},{"command":"wait","args":{"text":"<text>","app":"<app>","timeout":3000}}]'`.
  Entry args mirror the CLI arguments, with `ref_id` for the ref; an unknown field fails with `INVALID_ARGS` naming the accepted ones. `batch` runs sequential steps in one process, but outer `ok: true`
  and exit 0 can include failures. Read each entry's `ok`, even with `--stop-on-error`,
  which stops later steps after a failure. A batch `launch` takes arguments in the nested `args` array, as in `{"command":"launch","args":{"app":"<app>","args":["<value>"]}}`.
- Lifecycle verification: put an action immediately before its event `wait` in the same
  batch so the baseline is captured before the action; a later event wait can miss an
  already-completed transition. A surface a click opens late is a state: `wait --surface <kind> --app <app>`.
  If an event wait returns `details.retryable: false`, the event may have happened before its baseline. Check state with `wait --window`, `wait --surface`, or `list-windows`. A duration-only wait needs no permissions. Mixing options from different modes returns `INVALID_ARGS`.
  A timeout with `details.last_error.code: APP_NOT_FOUND` means the target exited or never registered.
  For `wait --element <ref> --predicate actionable`, the default action is a click. For text input, specify `--action type`, `set-value`, or `clear`.
- When several instances match, use `--window-id` from `list-windows` with `wait` for text, menus, or surfaces, `list-surfaces`, or `close-app`. The window identifies the app instance. Check the other windows it owns before closing it. Use `--timeout-ms` to bound `get` and `is`.
- Targeting: use `find` when the role or name is known; explore a large window with
  a skeleton snapshot and a `--root` drill.
- Tables: a table node reports `row_count` and `column_count`; a skeleton keeps it as one
  node, so drill it with `--root`. `set-value` on a cell that lists `SetValue` writes the
  cell; read it again to verify. A cell ref can become stale when its text changes, including after your own write. Find the cell again.
- By default `type` reads back text and reports `details.typing` with the chunk count, confirmed UTF-16 units, echo status, and median echo latency when available. A contradiction stops retyping. On `TEXT_DROPPED`, read the field before resuming after the confirmed prefix. A one-shot write can report `unavailable`. Setting `--interval-ms` disables echo pacing.
- `agent-desktop mcp` exposes each command as a tool over stdio. A server started without `--session` uses the session created by `desktop_session_start` until `desktop_session_end` or exit.
- `focus-window` requires headed mode. Check the Windows skill before using `minimize`, `maximize`, `restore`, `move-window`, `resize-window`, `scroll`, or `scroll-to`. Window sizes are physical pixels.
- Parallel tasks: create a session per task with `session start` and pass `--session`
  or `AGENT_DESKTOP_SESSION` to every command. Each agent uses refs from its own snapshots. The `session` command manages scopes. A shared session holds at most 128 snapshots. Frequent observations can evict another agent's refs.
- Concurrency: read-only observations of independent targets can run in parallel;
  actions take turns under the interaction lease. The caller must serialize multi-step
  edits to the same window because the lease does not make a workflow atomic.
- Visible cursors: `session start --cursor` enables the Windows overlay. It is
  presentation only, sends no input, and needs no `--headed`.
- Several cursors: add `--multi-agent` when starting a cursor session and pass a distinct
  `--agent-id` per agent on its commands; this does not change session or ref ownership.
- Review afterwards: sessions trace by default; inspect the session with `trace` (`trace show`)
  or make a self-contained viewer with `trace export`.
- Launch takes `--arg <value>` (repeatable; `--arg=-x` for a leading `-`), `--env KEY=VALUE` (no repeated key) and `--cwd <dir>`.
  `wait --window <title>` needs part of the title; with none, put `wait --event window-opened --app "<app>"` after the opener in one batch.
- `--stdin` keeps a trailing newline in the value. Send exact text with `printf '%s' "<text>"`; PowerShell appends a line ending to piped strings.
- Saving into a folder: choose the destination through the application's Save dialog
  and check the file on disk. `--trace PATH` needs a private file you own and a
  private folder; one that grants `Users` write is refused.
- For `press --app`, check the Windows platform skill for the background key routes.
- Secrets: run secret steps as separate `--stdin` commands, not batch JSON `text` or
  `value` fields, which expose secrets in process arguments. `--stdin` omits observed
  `value` fields from results; it does not redact later observations or screenshots.

## Refs and incomplete observations

Pass refs unchanged as `@<snapshot_id>:e<N>`, for example `@s8f3k2p9:e1`.
Quote them in PowerShell, where a bare `@token` invokes splatting.
Refs belong to their snapshot and session. `session start` does not activate later processes:
a session-owned ref still requires the same `--session` or `AGENT_DESKTOP_SESSION`.
Keep that scope from observation through verification.

After a UI change, re-observe the affected region. A root drill keeps its snapshot
id and refs outside that subtree, including the root, but replaces descendant refs.
Refs re-identify live elements; they are not coordinates or a promise that a widget
instance survives. Without a native element token, identity must be unique in the
whole window, or inside the nearest ancestor that is unique (a cell inside its
row), at capture and resolution. Values and bounds are not identity.

- `TREE_TOO_LARGE` means the snapshot ref map exceeds 1 MB. Try `snapshot --skeleton`, then drill into a single subtree with `--root`. Lowering `--max-depth` only helps if the tree is deep.
- `STALE_REF` means no matching live element or a stale native token. Observe again.
- `AMBIGUOUS_TARGET` means multiple matches or unproven capture identity. Identical
  twins that no unique ancestor separates stay ambiguous after another snapshot or
  a narrower drill; choose a unique control. If capture identity was unproven because the read was incomplete, finish
  the observation before acting.
- `SNAPSHOT_NOT_FOUND` means the snapshot is absent in the current scope. Check the
  session before taking a replacement snapshot.

Read `data.complete` even on success: `complete: false` or `truncated` means missing
evidence, not absence; use a larger budget or drill a proven root.
For `identity_unproven` on a tokenless ref, take a new whole-window snapshot with
enough budget; drilling that unproven ref cannot repair it.
A timed-out root drill returns no partial replacement.
A thin accessibility tree does not prove an empty window or folder.

## Delivery and damage prevention

Action results carry `data.disposition`; errors carry `error.disposition`.
Only `not_delivered` permits a safe retry. `delivered_verified` confirms the
reported readback, not the whole task. `delivered_unverified`, `delivery_uncertain`,
and `unknown` do not prove that nothing happened. A click or select carries `effect`:
`observed` verifies it; `indeterminate` (a change the app can make by itself, see
`details.witness_diff`) and `not_observed` do not prove that nothing happened. If retry
is unsafe or missing, read live state first and never repeat an action blindly; use `details.post_state` when present. An action can land even when `ok` is false.

Held input fails closed: `key-down`, `key-up`, `mouse-down`, and `mouse-up` cannot
hold input across CLI calls until daemon-owned release exists. They return
`ACTION_NOT_SUPPORTED` with `not_delivered`.
Use `mouse-click`, `hover`, `mouse-move`, `mouse-wheel`, or `drag` for a complete gesture. See the Windows skill for the window message routes, `hover-click`, and `menu-select`.
For a semantic click at a visible point measured from the window frame, use `mouse-click --window-id <id> --window-xy X,Y`. A covered point fails before delivery. Use side-specific modifiers such as `lctrl` or `rshift` with `press`.
Use `list-displays` for display geometry and `open-system-surface` for shell surfaces. The clipboard commands are `clipboard-get`, `clipboard-set`, and `clipboard-clear`.

Do not bypass a blocked shortcut with `--force` unless the user authorized its
effect. Notification indices are positions, not identities: list again and copy
the expected app and title before a single-item mutation.

Batch is not a transaction and does not roll back earlier entries.
Never read a value through an app's own Copy command: it replaces the user's clipboard.
Treat snapshots, screenshots, notification bodies, clipboard reads, and session artifacts as sensitive data.
