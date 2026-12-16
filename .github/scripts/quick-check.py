#!/usr/bin/env python3
"""Fast repository sanity and the Actions schedule policy."""
import json
from pathlib import Path
import tomllib
import yaml

root = Path.cwd()
schedules = {"models-catalog.yml": "17 5 * * *", "quality.yml": "37 4 * * *"}
for path in [root / "package.json", *root.glob("packages/*/package.json"), *root.glob("apps/*/package.json")]:
    if path.is_file():
        json.loads(path.read_text(encoding="utf-8-sig"))
for name in ["Cargo.toml", "pyproject.toml"]:
    path = root / name
    if path.is_file():
        tomllib.loads(path.read_text())
for path in sorted((root / ".github/workflows").glob("*.y*ml")):
    workflow = yaml.safe_load(path.read_text())
    if not isinstance(workflow, dict) or not isinstance(workflow.get("jobs"), dict):
        raise SystemExit(f"{path}: expected a workflow with jobs")
    events = workflow.get("on", workflow.get(True, {}))
    if isinstance(events, str):
        events = {events: None}
    elif isinstance(events, list):
        events = dict.fromkeys(events)
    if not isinstance(events, dict):
        raise SystemExit(f"{path}: expected workflow triggers")
    expected = [{"cron": schedules[path.name]}] if path.name in schedules else None
    if events.get("schedule") != expected or ("schedule" in events and not expected):
        raise SystemExit(f"{path}: unexpected workflow schedule")
    if path.name in {"redcode.yml", "npm-release-recovery.yml"} and set(events) != {"workflow_dispatch"}:
        raise SystemExit(f"{path}: publication must be manual")
    if path.name == "quick-checks.yml":
        continue
    if any(event in events for event in ["pull_request", "pull_request_target", "merge_group"]):
        raise SystemExit(f"{path}: only quick checks may run on pull requests")
    if "push" in events:
        push = events["push"] or {}
        if not isinstance(push, dict) or not push.get("tags") or push.get("branches"):
            raise SystemExit(f"{path}: only intentional release-tag pushes are automatic")
print("Workflow syntax, manifests and CI trigger policy passed.")
