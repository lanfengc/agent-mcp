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

Use the core skill's headless observe, act, verify workflow. A platform capability
never authorizes `--headed`; only the user's explicit request does.

## Setup and permissions

Run `agent-desktop status` in the signed-in user's interactive desktop session.
`permissions.accessibility` reports whether UI Automation can be created:
`granted`, `denied`, or `unknown`. `automation` is `not_required`;
`screen_recording` is `not_required` when a capture backend is available,
otherwise `unknown`. There is no permission dialog that bypasses a session or
integrity boundary. Services, secure or locked desktops, and another user's
session are not supported targets.
Use `agent-desktop permissions` to recheck after the user fixes access.

Quote refs in PowerShell: `'@s8f3k2p9:e1'`. A bare `@token` invokes splatting.
Use `$env:NAME = 'value'` for environment variables.
Windows PowerShell 5.1 drops the double quotes in a JSON argument: pass `($json -replace '"','\"')` to `batch`, which has no stdin or file route.
PowerShell appends a line ending to piped text, so `--stdin` keeps it; use `cmd /c "agent-desktop set-value '<ref>' --stdin < file.txt"` for exact text.

## Platform behavior

- A covered window can be driven headless; minimized controls report offscreen.
  Headless `restore` of a minimized window is refused with `POLICY_DENIED` and nothing is sent, because some applications (the Management Console, Character Map) activate themselves when restored whatever show command is used. Stop on that refusal; restoring a maximized window stays headless.
- UIPI (User Interface Privilege Isolation) blocks input into a higher-integrity
  process. Ask the user to run the CLI at the target's integrity level when needed;
  a working observation does not establish input permission.
- Headless routes use UIA patterns, legacy accessibility and native control
  messages; none takes the foreground. `agent-desktop type`, `agent-desktop right-click`,
  `agent-desktop focus`, an expand that opens a popup (combo box, menu), `agent-desktop scroll-to`
  on an item of a Win32 tree view and physical input need headed mode; a semantic value write may work instead when it matches the user's task.
  Never retry a refusal headed.
- A ref must be unique in its window, or inside its nearest unique ancestor (a
  cell inside its row), at capture and resolution. A root drill cannot make
  identical twins unique. Choose a distinct control.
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
- A field whose text is longer than 2048 characters cannot be read: `get` returns `ACTION_FAILED` with `details.kind: "value_exceeds_read_limit"` and the length. Do not retry it. `clear`, `set-value`, `focus` and `click` on its ref still work.
- `agent-desktop launch` takes an absolute executable path or a bare program name in the
  Windows or System32 directory, not an arbitrary display name or a PATH search.
  Without `--activate` the process starts with a show-window hint that asks for no
  activation. A window that takes the foreground or the top of the window order is
  sent back below the window that had it, and the result reports `focus_returned: true`,
  or `false` with a suggestion. A window you switched to is never touched.
- Chromium/Electron trees can be thin while accessibility settles. Finish a bounded observation before concluding content is absent.
- An open application menu is the `menu` surface; there is no `menubar` surface. An owned popup window
  of the app (a ribbon drop-down) is a `popover`: `list-surfaces` lists it, `snapshot --surface popover` reads it.
  When several popovers are open, name one with `--app <app> --window-id <its w-id from list-surfaces>`;
  without a name the read is refused with `AMBIGUOUS_TARGET` rather than reading a different popover.
  Shell surfaces are separate from ordinary window inventory. `quick-settings`
  refuses with `INVALID_ARGS` naming `action-center`.
- Notification reads adopt an already-open Action Center headless; opening it
  and notification mutations require headed permission. Indices can reorder:
  copy the expected app and title from a fresh listing before a single-item action.
- `agent-desktop wait --notification` opens and closes the center per poll when it was closed
  on entry, but leaves an already-open center open. Budget for the measured
  1254.2 ms per poll median plus the polling interval; transient toasts can be missed.
- `agent-desktop cursor-overlay enable` reports `rendered: true` only after renderer acknowledgement.
  It does not move the physical pointer, and headed actions skip its travel animation.
- Sandboxes are not available on Windows yet; for your own container see `agent-browser.dev/desktop/guides/docker-container`.

Value verification is not application commit: `delivered_verified` with
`element_value` confirms only the field. `unavailable` means readback evidence
was missing, not that delivery failed. `post_action_verification` means the
readback contradicted the request after delivery, so inspect `post_state` without
retrying. Only `slider`, `incrementor`, `scrollbar`, and `handle` compare numeric
values with tolerance; a `textfield` compares exactly, even if the app reformats it.

## Background window coordinates

Use the same window id for observation, input and verification. When a snapshot
exposes no actionable ref, run `screenshot --window-id ID --ocr`. Pass the
returned capture id and image pixels to `mouse-click --window-id ID --capture-id TOKEN --xy X,Y`.
For coordinates measured from the top-left of the client area use
`mouse-click --window-id ID --client --xy X,Y`. Without either option,
the coordinates are screen pixels. The window id selects background delivery. For a slow capture or OCR read, set
`screenshot --timeout-ms MS` (default 10000).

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
Use `--cursor-fallback` or `--restore-minimized` only for a task that permits
moving the physical cursor or showing the target window.

## Background keys and text

`press return --window-id ID` posts a key down and key up to the named window.
The headless default uses this route for bare `return`, `escape`, `tab`, `space`,
`backspace`, `forwarddelete`, arrow keys, `home`, `end`, `pageup`, `pagedown`,
and `f1` through `f12`. Add `--background` to request this route explicitly.
Modifier chords and character keys are refused with `--background`. Without it,
they retain the focused-key behavior. `--headed` selects the foreground route
and cannot be combined with background delivery.

`press --text "A中😀" --window-id ID` posts each UTF-16 unit as `WM_CHAR` to
the window's identifiable keyboard-focus child. Text accepts 1 to 10,000
UTF-16 units with no NUL. When the window has no identifiable keyboard-focus
child, a fresh background click can supply a receiver HWND in
`data.details.target_hwnd`. Pass it as `--receiver-hwnd HWND` with the
same `--window-id`. The tool checks that the receiver still exists inside that
window. A text call without a verified receiver fails before posting.

```powershell
agent-desktop press --text "A中😀" --window-id w-123 --receiver-hwnd w-456
```

For MCP, call `desktop_press` with `text`, `window_id`, and, when needed,
`receiver_hwnd`. The `combo` field takes a named key instead of `text`.

The result names the actual `target_hwnd` and reports `delivered_unverified`.
Read the target's new state before reporting an effect or retrying. A failed
call may have posted part of a text string, so inspect the field before any
retry. The tool does not move the physical cursor or activate the target window.

## Troubleshooting

Read the disposition before applying a fix. Match both the code and message.

| Code and message pattern | Cause and fix |
| --- | --- |
| `PERM_DENIED`: `UI Automation access is denied for this process` | A restricted token or noninteractive session cannot use UIA. Run in the user's interactive session with an allowed token. |
| `PERM_DENIED`: UIPI, integrity, or elevated target | The target has higher integrity. Ask the user to provide a matching-integrity caller; do not assume observation grants input access. |
| `POLICY_DENIED`: foreground, physical input, or closed Action Center | The route needs headed mode. Stop and tell the user which operation needs it; do not add `--headed`. |
| `STALE_REF`: `Stored ref does not match any live element` (`resolve_no_candidate`) | The adapter could not land the ref. Take a fresh snapshot in the same session; do not infer delivery from the missing target. |
| `ACTION_FAILED`: post-action verification or requested value mismatch | Delivery occurred but readback differs, possibly because the app reformatted the value. Inspect live state and `details.post_state`; do not repeat the write. |
| `PERM_DENIED`: `private file DACL grants an untrusted principal` | The state folder grants access beyond trusted principals. Keep only the user, SYSTEM, and Administrators on the folder, or point `AGENT_DESKTOP_HOME` at a new folder under the user profile and let the tool create it. |
| `PERM_DENIED`: `private file parent is owned by a foreign principal` | The state folder's owner is not eligible for this process. Point `AGENT_DESKTOP_HOME` at a new folder under the user profile and let the tool create it; do not take over another principal's folder. |
