---
name: agent-desktop-windows
tags: windows-automation, accessibility, uia, ai-agent, gui-automation, cli
requirements:
  - agent-desktop
description: >
  Windows setup and troubleshooting for agent-desktop: PowerShell refs,
  interactive sessions, UIPI, foreground-safe routes, and verification.
---

# agent-desktop on Windows

Use the core skill's headless observe, act, verify workflow. A platform capability never authorizes `--headed`; only the
user's explicit request does.

## Setup and permissions

The executable links the Microsoft C runtime statically, so it needs no Visual C++ Redistributable.
Run `agent-desktop status` in the signed-in user's interactive desktop session. `permissions.accessibility` reports whether
UI Automation can be created: `granted`, `denied`, or `unknown`. `automation` is `not_required`; `screen_recording` is
`not_required` when a capture backend is available, otherwise `unknown`. There is no permission dialog that bypasses a
session or integrity boundary. Services, secure or locked desktops, and another user's session are not supported targets. Use
`agent-desktop permissions` to recheck after the user fixes access.

Quote refs in PowerShell: `'@s8f3k2p9:e1'`; a bare `@token` invokes splatting. Use `$env:NAME = 'value'` for environment variables.
Windows PowerShell 5.1 drops the double quotes in a JSON argument: pass `($json -replace '"','\"')` to `batch`, which has no stdin or file route.
PowerShell appends a line ending to piped text, so `--stdin` keeps it; use `cmd /c "agent-desktop set-value '<ref>' --stdin < file.txt"` for exact text.

## Platform behavior

- `resize-window --width` and `--height` are physical pixels, the same space as the window frame; a verified report names `details.units: "px"`.
- A covered window can be driven headless. A snapshot of a minimized window marks every element `offscreen`, so restore it before using ref actions. In ordinary mode, restoring a minimized window requires `--headed`. Restoring a maximized window stays headless. See [Background-only mode](#background-only-mode) for an explicit restore by window ID.
- `mouse-click --window-id <id> --window-xy X,Y` uses pixels from the window frame and first tries an accessibility click. Ordinary mode can move the pointer for a verified physical click if the semantic route sent nothing. The tool attempts to return the previous focus and pointer after the action. Side-specific modifiers such as `lwin`, `rwin`, `lsuper`, `lalt`, `ralt`, `lctrl` and `rshift` name one physical key.
- UIPI (User Interface Privilege Isolation) blocks input into a higher-integrity process. Ask the user to run the CLI at the target's integrity level when needed; a working observation does not establish input permission.
- UI Automation, legacy accessibility and native control messages support background input. Ordinary mode restores minimized input targets. `agent-desktop click`, `agent-desktop right-click` and `agent-desktop type` can switch to the foreground if a window ref has no available background route. `agent-desktop focus` on an identified window ref moves focus directly in ordinary mode. Expansions that take the foreground and some `scroll-to` routes still require `--headed`. `type` can read the target back and report `delivered_verified`. If paced physical typing reports `TEXT_DROPPED`, read the field and retype only the missing text. Strict background mode may refuse an input when the control needs physical input. Check the disposition before any retry.
- A ref must be unique in its window, or inside its nearest unique ancestor (a cell inside its row), at capture and resolution. A root drill cannot make identical twins unique. Choose a distinct control.
- `press escape --window-id ID` posts Escape to that window in the background.
  `press escape --app NAME` still uses the focused-key route. A focused-key
  refusal can collapse an open menu, combo box or split button through
  `ExpandCollapsePattern.Collapse`, with readback of the closed state.
  `collapse` of an open combo box or menu item works headless, and reports `not_delivered` when it is already closed.
- A bare named key with `press KEY --window-id ID` uses background window
  messages in headless mode. Chords and character keys keep the focused-key
  route. `press --background` requires a window id and refuses unsupported keys.
- `--trace PATH`: the file's folder must exist and have a private DACL (you, SYSTEM, Administrators). A folder that grants `Users` write gives `INVALID_ARGS`.
- A grid reports `row_count` and `column_count`. A row is a record: find it by its own name, and its cells through it. `agent-desktop click` on a grid cell that lists `Click` selects the row that holds it. A cell carries no grid position.
- A virtualized list builds only the rows near the screen. `agent-desktop select '@s8f3k2p9:e4' "<name>"` reaches a far row by name when the list exposes the item container pattern. A ref to a row that scrolled out of the built set answers `STALE_REF`; select it by name again.
- `set-value` and `clear` on a native Edit or RichEdit control replace the text as an edit (select all, then `EM_REPLACESEL`), so the app sees a change and asks to save on close. The step is `Win32.EM_REPLACESEL`. No focus moves.
- A field whose text is longer than 2048 characters cannot be read: `get` returns `ACTION_FAILED` with `details.kind: "value_exceeds_read_limit"` and the length. Do not retry it. `clear`, `set-value`, `focus` and `click` on its ref still work.
- `agent-desktop launch` takes an absolute path, a bare name in System32 or the Windows directory, a name registered under the
  `App Paths` registry key (`chrome`), or a packaged app's id from `Get-StartApps` (`<family>!<app>`, or
  `shell:AppsFolder\<id>`); not a display name or PATH search. Helpers of one program count as one instance. An instance
  with no window (a tray app) cannot be attached to, so the launch starts the program again. Without `--activate` the
  process starts with a show-window hint that asks for no activation, and a packaged app is attached to the one running
  instance that shows a window; it goes to the activation manager, which always raises it, only when it has no window,
  carries arguments, or asks to activate, and the guard puts the user's window back the same way. A window that takes the
  foreground or the top of the window order is sent back below the window that had it, and the result reports
  `focus_returned: true`, or `false` with a suggestion. A window you switched to is never touched.
- Chromium/Electron trees can be thin while accessibility settles. Finish a bounded observation before concluding content is absent.
- An open application menu is the `menu` surface; there is no `menubar` surface. An owned popup window of the app (a ribbon drop-down) is a `popover`: `list-surfaces` lists it, `snapshot --surface popover` reads it. When several popovers are open, name one with `--app <app> --window-id <its w-id from list-surfaces>`; without a name the read is refused with `AMBIGUOUS_TARGET` rather than reading a different popover. Shell surfaces are separate from ordinary window inventory. `quick-settings` refuses with `INVALID_ARGS` naming `action-center`.
- Verified on Server 2019 only: Action Center opens with Win+A (Win+N from build 22000, untested). `click` on an Expand-only button toggles it and needs `--headed`; a press that opens a modal returns `delivered_verified` once a new window shows, so read the dialog by its window id. A `TextPattern` control with no `ValuePattern` takes `type` and `get` reads its text. A tree hidden by higher integrity returns `PERM_DENIED`.
- `list-notifications` can read an open Action Center headless. Opening it, `notification-action`, `dismiss-notification`, and `dismiss-all-notifications` require headed permission. Indices can change. Copy the expected app and title from a fresh listing before a single-item action.
- `agent-desktop wait --notification` opens and closes the center per poll when it was closed on entry, but leaves an already-open center open. Budget for the measured 1254.2 ms per poll median plus the polling interval; transient toasts can be missed.
- `agent-desktop cursor-overlay enable` reports `rendered: true` only after renderer acknowledgement. The renderer starts from `agent-desktop.exe` or the npm `agent-desktop-win32-<x64|arm64>.exe`. It does not move the physical pointer, and headed actions skip its travel animation.
- The `sandbox` command has no Windows provider.

Value verification is not application commit: `delivered_verified` with `element_value` confirms only the field.
`unavailable` means readback evidence was missing, not that delivery failed. `post_action_verification` means the readback
contradicted the request after delivery, so inspect `post_state` without retrying. Only `slider`, `incrementor`, `scrollbar`,
and `handle` compare numeric values with tolerance; a `textfield` compares exactly, even if the app reformats it.

## Read a single window

Use `snapshot --window-id W --observe auto --compact` to try UI Automation, then
Windows OCR on the same window. If OCR finds no text or is unavailable, inspect
the returned image. Switch to `--observe image` for icons or missing details.
Use the matching `capture_id` for image pixels. A near-uniform frame can mean
an empty window or a capture problem. Check `capture_backend` and
`blank_suspected` before using coordinates. Observation never restores a
minimized window. Restore it explicitly by ID only when requested.

## Background-only mode

Set `AGENT_DESKTOP_BACKGROUND_ONLY=1` for the CLI or MCP server to limit input to accessibility actions
and window messages. Moving the pointer over the target or making the target the foreground window
does not pause delivery. The tool refuses `--headed`, physical keyboard and pointer input,
clipboard access, cursor fallback, and temporary restores. It leaves focus where the user or app
puts it instead of attempting to return focus automatically.

Use `list-windows` to confirm the target, then use a fresh ref or the exact `--window-id`.
For text sent through `press --text`, pass `--receiver-hwnd` with the observed receiver.
When a minimized window needs to be shown, use `restore --window-id ID` only when requested.
This sends a Windows show request without activation. The app can still activate itself or open
a dialog. Observe the target again after the restore and before sending input.

If a native dialog disables the target, input returns `ACTION_NOT_SUPPORTED` and may name the
dialog in `error.details.blocking_window_id`. Observe that window before deciding how to proceed.

## Background window coordinates

Use the same window id for observation, input and verification. For a click measured from the top-left of the entire window, use `mouse-click --window-id ID --window-xy X,Y`. Ordinary mode can raise the target briefly if it is covered. The point must belong to the verified window before the physical click. Keep `--window-xy` separate from the background message options below.

For a window message, use `--xy`. When a snapshot
exposes no actionable ref, run `agent-desktop screenshot --window-id ID --ocr`. Pass the
returned capture id and image pixels to `mouse-click --window-id ID --capture-id TOKEN --xy X,Y`.
For coordinates measured from the top-left of the client area use
`mouse-click --window-id ID --client --xy X,Y`. Without either option,
`--xy` takes screen pixels. The window id selects background delivery. For a slow capture or OCR read, set
`screenshot --timeout-ms MS` (default 10000).

Take a new screenshot when input returns `STALE_REF` because the window moved, resized, or changed display scaling.

`mouse-wheel --window-id ID --capture-id TOKEN --x X --y Y --dy -3` sends
vertical wheel messages to the child HWND at that image point. Use `--client`
instead of `--capture-id` for root-client pixels. `--dx` sends horizontal wheel
lines. This route leaves the physical cursor and focus unchanged and rejects
`--modifiers`. Read a fresh screenshot or snapshot to confirm that content
scrolled before retrying a `delivered_unverified` result.

For a hover menu, use `hover --window-id ID --capture-id TOKEN --xy X,Y` on the
label. This sends a move, waits for the system hover delay, then sends a hover
notification. Each send waits for the receiving window procedure to return.
Use `mouse-move` with the same arguments for a move alone. Both leave the
system cursor in place. Take a new snapshot or screenshot to verify the menu
appeared before selecting an item.

Use `mouse-wheel --window-id ID --capture-id TOKEN --x X --y Y --dy -2`
to scroll at a point in the window screenshot. To drag within one input
window, pass `drag --window-id ID --capture-id TOKEN --from-xy X1,Y1 --to-xy X2,Y2`.
Read the window again to verify the position after the gesture.

For a menu that closes when the pointer leaves its trigger, use `hover-click`
with native Windows background mouse delivery. Pass `--window-id`
and three client-pixel positions in `X,Y` format. Set `--anchor` to the
trigger, `--item` to the menu entry, and `--away` to a blank area outside
the menu. Pass a base64-encoded PNG cropped from an observed open menu in
`--template-png`. Center the crop on the item and include its identifying
text. The command holds the trigger, checks the image, presses and releases
the item, and moves the virtual pointer away. Read a fresh snapshot to confirm
the destination and that the menu closed. MCP exposes the same operation as
`desktop_hover_click`.

For a menu exposed as an accessible link, use `menu-select` with native Windows
background mouse delivery. Give the root window id, distinct root-client
`--anchor`, `--item`, and `--away` points, and the link's exact accessible
`--link-name`. The command clicks the anchor in the background, selects the
unique visible link at the item through its accessibility action, then moves
the virtual pointer away. Its default deadline is 15000 ms and maximum is
30000 ms. The receipt reports delivery without proving the destination;
inspect a fresh snapshot before any retry. MCP names it `desktop_menu_select`.

```powershell
agent-desktop menu-select --window-id w-123 --anchor 40,50 --item 140,50 --away 240,100 --link-name "Menu item"
```

A posted click goes to the nested child HWND at the point inside the target window.
The tool leaves the physical cursor in place. An application can ignore the messages.
Read the target window again after `delivered_unverified`. Headless MCP screenshots
leave minimized windows in place and report when a fresh frame is unavailable.
In ordinary mode a minimized target is restored without activation before input. Use client or window-relative coordinates that remain valid after restoration, or get a fresh screenshot for image coordinates. The explicit `--restore-minimized` flag retains temporary restoration for a posted click.

## Background keys and text

`press return --window-id ID` posts a key down and key up to the named window.
The headless default uses this route for bare `return`, `escape`, `tab`, `space`,
`backspace`, `forwarddelete`, arrow keys, `home`, `end`, `pageup`, `pagedown`,
and `f1` through `f12`. Add `--background` to request this route explicitly.
Modifier chords and character keys are refused with `--background`. Ordinary mode can bring the named window forward when delivering those keys and return the previous focus afterward. `--headed` selects the foreground route and cannot be combined with background delivery.

`press --text "A中😀" --window-id ID` posts each UTF-16 unit as `WM_CHAR` to
the window's identifiable keyboard-focus child. Text accepts 1 to 10,000
UTF-16 units with no NUL. When the window has no identifiable keyboard-focus
child, a fresh background click can supply a receiver HWND in
`data.details.target_hwnd`. Pass it as `--receiver-hwnd HWND` with the
same `--window-id`. The tool checks that the receiver still exists inside that
window. A text call without a verified receiver fails before posting.

Background-only mode requires an explicit `--receiver-hwnd` for `press --text`. It keeps that
receiver for the whole call, even if the user moves focus to another control.
Without an explicit receiver, a bare named key in this mode requires a focus control in the
named window that still holds that window's keyboard focus before delivery.

```powershell
agent-desktop press --text "A中😀" --window-id w-123 --receiver-hwnd w-456
```

For MCP, call `desktop_press` with `text`, `window_id`, and `receiver_hwnd` for background-only
text delivery. The `combo` field takes a named key instead of `text`.

The result names the actual `target_hwnd` and reports `delivered_unverified`.
Read the target's new state before reporting an effect or retrying. A failed
call may have posted part of a text string, so inspect the field before any
retry. The tool does not move the physical cursor or activate the target window.

## Troubleshooting

Read the disposition before applying a fix. Match both the code and message.

| Code and message pattern | Cause and fix |
| --- | --- |
| `INTERNAL`: `EnumWindows failed to enumerate top-level windows` | The caller runs on a window station or desktop it cannot read, as a sandbox, a service or an ssh login does. The adapter already tried the `Default` desktop of its station. `platform_detail` and `details` give `win32_error`, `window_station`, `desktop`, `session_id` and `desktop_attach_error`. Run agent-desktop in the user's interactive session (`WinSta0\Default`). |
| `PERM_DENIED`: `UI Automation access is denied for this process` | A restricted token or noninteractive session cannot use UIA. Run in the user's interactive session with an allowed token. |
| `PERM_DENIED`: UIPI, integrity, or elevated target | The target has higher integrity. Ask the user to provide a matching-integrity caller; do not assume observation grants input access. |
| `POLICY_DENIED`: foreground, physical input, or closed Action Center | The route needs headed mode. Stop and tell the user which operation needs it; do not add `--headed`. |
| `ACTION_NOT_SUPPORTED` with `details.kind` `blocking_popup` | A native dialog disabled the target window. Observe `details.blocking_window_id` before choosing another action. |
| `STALE_REF`: `Stored ref does not match any live element` (`resolve_no_candidate`) | The adapter could not land the ref. Take a fresh snapshot in the same session; do not infer delivery from the missing target. |
| `TIMEOUT` from `close-app`, `details.cause: dialog_pending` | A dialog (a save prompt) in `details.sheets` holds the app; it has not exited. Answer it; `--force` discards unsaved work. |
| `ACTION_FAILED`: post-action verification or requested value mismatch | Delivery occurred but readback differs, possibly because the app reformatted the value. Inspect live state and `details.post_state`; do not repeat the write. |
| `PERM_DENIED`: `private file DACL grants an untrusted principal` | The state folder grants access beyond trusted principals. Keep only the user, SYSTEM, and Administrators on the folder, or point `AGENT_DESKTOP_HOME` at a new folder under the user profile and let the tool create it. |
| `INTERNAL`: `lock directory is not trustworthy` with `details.kind` `lease_directory_untrusted` | The per-user lock folder under `C:\ProgramData\agent-desktop` was created by another account or elevation, or an access check on it was refused. `details.path` names the folder and `details.step` the failed call. Nothing was sent (`not_delivered`). Remove that folder as an administrator so the tool creates it again; do not edit its permissions. |
| `PERM_DENIED`: `private file parent is owned by a foreign principal` | The state folder's owner is not eligible for this process. Point `AGENT_DESKTOP_HOME` at a new folder under the user profile and let the tool create it; do not take over another principal's folder. |
