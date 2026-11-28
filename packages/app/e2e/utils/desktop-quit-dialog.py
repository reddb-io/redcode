import json
import sys

import pyatspi


def enabled_buttons(node):
    if node.getRole() == pyatspi.ROLE_PUSH_BUTTON:
        state = node.getState()
        if state.contains(pyatspi.STATE_SHOWING) and state.contains(pyatspi.STATE_ENABLED):
            yield node
    for child in node:
        if child is not None:
            yield from enabled_buttons(child)


owner = int(sys.argv[1])
desktop = pyatspi.Registry.getDesktop(0)
dialogs = [
    window
    for app in desktop
    if app is not None and app.get_process_id() == owner
    for window in app
    if window is not None and window.name == "Quit Redcode"
]
buttons = list(enabled_buttons(dialogs[0])) if len(dialogs) == 1 else []
if len(sys.argv) == 2:
    print(json.dumps([button.name for button in buttons]))
else:
    matches = [button for button in buttons if button.name == sys.argv[2]]
    if len(matches) != 1 or not matches[0].queryAction().doAction(0):
        raise SystemExit(f"Could not invoke native dialog button {sys.argv[2]!r}")
