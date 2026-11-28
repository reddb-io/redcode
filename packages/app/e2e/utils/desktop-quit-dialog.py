import csv
import io
import json
import subprocess
import sys


def run(*args, input=None):
    return subprocess.run(args, input=input, capture_output=True, check=True, timeout=8).stdout


def buttons(window):
    # GTK's accessibility tree did not expose the controls in CI. Match the visible
    # labels directly so the test does not depend on GTK's button order.
    geometry = dict(line.split("=", 1) for line in run("xdotool", "getwindowgeometry", "--shell", window).decode().splitlines())
    height = int(geometry["HEIGHT"])
    bottom = max(0, height - 48)
    screenshot = run("import", "-window", window, "-crop", f"{geometry['WIDTH']}x{height - bottom}+0+{bottom}",
                     "+repage", "-resize", "300%", "png:-")
    tsv = run("tesseract", "stdin", "stdout", "--psm", "11", "tsv", input=screenshot).decode()
    words = sorted((row for row in csv.DictReader(io.StringIO(tsv), delimiter="\t") if row["text"].strip()),
                   key=lambda row: int(row["left"]))
    text = [word["text"].strip() for word in words]
    found = []
    index = 0
    while index < len(words):
        if text[index:index + 4] == ["Quit", "and", "stop", "server"]:
            last = index + 3
        elif text[index] in ("Quit", "Cancel"):
            last = index
        else:
            index += 1
            continue
        label = " ".join(text[index:last + 1])
        first_word, last_word = words[index], words[last]
        x = (int(first_word["left"]) + int(last_word["left"]) + int(last_word["width"])) // 6
        y = bottom + (2 * int(first_word["top"]) + int(first_word["height"])) // 6
        found.append((label, x, y))
        index = last + 1
    return found


owner = sys.argv[1]
search = subprocess.run(["xdotool", "search", "--all", "--onlyvisible", "--pid", owner, "--name", "^Quit Redcode$"],
                        capture_output=True, timeout=8, check=False)
windows = search.stdout.decode().splitlines()
if len(windows) != 1:
    if len(sys.argv) == 2:
        print("[]")
        sys.exit(0)
    raise SystemExit("Expected one visible Quit Redcode window owned by the packaged app")
window = windows[0]
found = buttons(window)
if len(sys.argv) == 2:
    print(json.dumps([label for label, _, _ in found]))
else:
    match = [(x, y) for label, x, y in found if label == sys.argv[2]]
    if len(match) != 1:
        raise SystemExit(f"Expected one visible native button named {sys.argv[2]!r}")
    x, y = match[0]
    run("xdotool", "mousemove", "--window", window, str(x), str(y), "click", "1")
