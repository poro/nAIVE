#!/usr/bin/env python3
"""Create or update GitHub issues from docs/roadmap/tasks.yaml.

    scripts/roadmap/gen-tasks.py --dry-run
    scripts/roadmap/gen-tasks.py

Each task becomes an issue labelled `roadmap` and `family:<id>`. The issue
body carries a stable `roadmap-id` marker so a second run updates the same
issue instead of opening another. `--dry-run` prints the issues and writes
nothing.

An agent claims a task by assigning the issue and pushing its branch.
`--lapse-claims` unassigns a claim whose branch has had no push for 24 hours.

GitHub access uses GH_TOKEN or GITHUB_TOKEN, or the `gh` CLI when it is
logged in. Dry-run needs neither unless `--against-github` is set.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from datetime import datetime, timedelta, timezone
from pathlib import Path

try:
    import yaml
except ImportError as error:  # pragma: no cover - environment guard
    raise SystemExit("PyYAML is required: python3 -c 'import yaml'") from error

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
DEFAULT_TASKS = REPO_ROOT / "docs" / "roadmap" / "tasks.yaml"
DEFAULT_REPO = "poro/nAIVE"
MARKER_RE = re.compile(r"<!--\s*roadmap-id:\s*([^\s]+)\s*-->")
REQUIRED_FIELDS = ("family", "id", "title", "owned", "check", "size")
CLAIM_LAPSE = timedelta(hours=24)
USER_AGENT = "naive-roadmap-gen-tasks"


def load_tasks(path: Path) -> list[dict]:
    """Read and validate the task list. Duplicate ids fail closed."""
    data = yaml.safe_load(path.read_text())
    if not isinstance(data, dict) or not isinstance(data.get("tasks"), list):
        raise SystemExit(f"{path}: expected a mapping with a 'tasks' list")
    tasks = []
    seen = set()
    for index, raw in enumerate(data["tasks"], start=1):
        if not isinstance(raw, dict):
            raise SystemExit(f"{path}: task {index} is not a mapping")
        missing = [field for field in REQUIRED_FIELDS if field not in raw]
        if missing:
            raise SystemExit(f"{path}: task {index} missing {', '.join(missing)}")
        task_id = str(raw["id"]).strip()
        if not task_id:
            raise SystemExit(f"{path}: task {index} has an empty id")
        if task_id in seen:
            raise SystemExit(f"{path}: duplicate task id {task_id}")
        seen.add(task_id)
        owned = raw["owned"]
        if isinstance(owned, str):
            owned = [owned]
        if not isinstance(owned, list) or not owned or not all(isinstance(p, str) and p for p in owned):
            raise SystemExit(f"{path}: task {task_id} needs a non-empty owned path list")
        tasks.append(
            {
                "family": str(raw["family"]).strip(),
                "id": task_id,
                "title": str(raw["title"]).strip(),
                "owned": [str(p) for p in owned],
                "check": str(raw["check"]).strip(),
                "size": str(raw["size"]).strip(),
            }
        )
    if not tasks:
        raise SystemExit(f"{path}: no tasks")
    return tasks


def issue_title(task: dict) -> str:
    return f"[{task['id']}] {task['title']}"


def family_label(task: dict) -> str:
    return f"family:{task['family']}"


def issue_labels(task: dict) -> list[str]:
    return ["roadmap", family_label(task)]


def branch_name(task: dict) -> str:
    family = task["family"].lower()
    slug = re.sub(r"[^a-z0-9]+", "-", task["id"].lower()).strip("-")
    return f"{family}/{slug}"


def issue_body(task: dict) -> str:
    owned = "\n".join(f"- `{path}`" for path in task["owned"])
    return (
        f"<!-- roadmap-id: {task['id']} -->\n"
        f"\n"
        f"**Family:** {task['family']}\n"
        f"**Size:** {task['size']}\n"
        f"**Owned paths:**\n"
        f"{owned}\n"
        f"\n"
        f"**Check:** {task['check']}\n"
        f"\n"
        f"**Claim:** assign this issue and push `{branch_name(task)}`. "
        f"A claim with no push for 24 hours lapses.\n"
        f"\n"
        f"Read `docs/agents/brief.md` and `docs/roadmap.md` before starting. "
        f"Fill in `.github/pull_request_template.md`.\n"
    )


def labels_of(issue: dict) -> list[str]:
    names = []
    for label in issue.get("labels") or []:
        if isinstance(label, str):
            names.append(label)
        elif isinstance(label, dict) and label.get("name"):
            names.append(label["name"])
    return names


def issue_marker(issue: dict) -> str | None:
    match = MARKER_RE.search(issue.get("body") or "")
    return match.group(1) if match else None


def desired_issue(task: dict) -> dict:
    return {
        "title": issue_title(task),
        "body": issue_body(task),
        "labels": issue_labels(task),
    }


def normalize_text(value: str | None) -> str:
    return (value or "").replace("\r\n", "\n").strip()


def issue_matches(issue: dict, desired: dict) -> bool:
    return (
        normalize_text(issue.get("title")) == normalize_text(desired["title"])
        and normalize_text(issue.get("body")) == normalize_text(desired["body"])
        and sorted(labels_of(issue)) == sorted(desired["labels"])
    )


def index_issues(issues: list[dict]) -> dict[str, dict]:
    found = {}
    for issue in issues:
        if issue.get("pull_request"):
            continue
        marker = issue_marker(issue)
        if not marker:
            continue
        if marker in found:
            raise SystemExit(
                f"duplicate roadmap-id {marker} on issues "
                f"#{found[marker]['number']} and #{issue['number']}"
            )
        found[marker] = issue
    return found


def plan_sync(tasks: list[dict], issues: list[dict]) -> list[dict]:
    """Return create/update/unchanged actions in task order."""
    existing = index_issues(issues)
    actions = []
    for task in tasks:
        desired = desired_issue(task)
        current = existing.get(task["id"])
        if current is None:
            action = "create"
            number = None
        elif issue_matches(current, desired):
            action = "unchanged"
            number = current.get("number")
        else:
            action = "update"
            number = current.get("number")
        actions.append(
            {
                "action": action,
                "id": task["id"],
                "number": number,
                "task": task,
                "desired": desired,
            }
        )
    return actions


def format_plan(actions: list[dict], dry_run: bool) -> str:
    lines = []
    counts = {"create": 0, "update": 0, "unchanged": 0}
    mode = "dry-run" if dry_run else "apply"
    lines.append(f"{mode}: {len(actions)} tasks")
    for item in actions:
        counts[item["action"]] += 1
        task = item["task"]
        number = f" #{item['number']}" if item["number"] else ""
        lines.append(f"{item['action']:9} {task['id']}{number}  {issue_title(task)}")
        lines.append(f"          labels: {', '.join(issue_labels(task))}")
        lines.append(f"          owned: {', '.join(task['owned'])}")
        lines.append(f"          check: {task['check']}")
        lines.append(f"          size: {task['size']}")
        lines.append(f"          branch: {branch_name(task)}")
    lines.append(
        "summary: "
        f"{counts['create']} create, {counts['update']} update, "
        f"{counts['unchanged']} unchanged"
    )
    return "\n".join(lines) + "\n"


class GitHub:
    """Minimal GitHub REST client. Tests substitute a fake with the same methods."""

    def __init__(self, repo: str, token: str | None = None):
        self.repo = repo
        self.token = token or os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
        if not self.token:
            self.token = _gh_auth_token()

    def list_roadmap_issues(self) -> list[dict]:
        issues = []
        page = 1
        while True:
            chunk = self._request(
                "GET",
                f"/repos/{self.repo}/issues",
                query={"labels": "roadmap", "state": "all", "per_page": 100, "page": page},
            )
            if not chunk:
                break
            issues.extend(chunk)
            if len(chunk) < 100:
                break
            page += 1
        return issues

    def ensure_label(self, name: str, color: str, description: str) -> None:
        encoded = urllib.parse.quote(name, safe="")
        try:
            self._request("GET", f"/repos/{self.repo}/labels/{encoded}")
        except GitHubError as error:
            if error.status != 404:
                raise
            self._request(
                "POST",
                f"/repos/{self.repo}/labels",
                body={"name": name, "color": color, "description": description},
            )

    def create_issue(self, title: str, body: str, labels: list[str]) -> dict:
        return self._request(
            "POST",
            f"/repos/{self.repo}/issues",
            body={"title": title, "body": body, "labels": labels},
        )

    def update_issue(self, number: int, title: str, body: str, labels: list[str]) -> dict:
        return self._request(
            "PATCH",
            f"/repos/{self.repo}/issues/{number}",
            body={"title": title, "body": body, "labels": labels},
        )

    def list_events(self, number: int) -> list[dict]:
        events = []
        page = 1
        while True:
            chunk = self._request(
                "GET",
                f"/repos/{self.repo}/issues/{number}/events",
                query={"per_page": 100, "page": page},
            )
            if not chunk:
                break
            events.extend(chunk)
            if len(chunk) < 100:
                break
            page += 1
        return events

    def branch_pushed_at(self, branch: str) -> datetime | None:
        encoded = urllib.parse.quote(branch, safe="")
        try:
            ref = self._request("GET", f"/repos/{self.repo}/branches/{encoded}")
        except GitHubError as error:
            if error.status == 404:
                return None
            raise
        commit = ((ref.get("commit") or {}).get("commit") or {}).get("committer") or {}
        stamp = commit.get("date")
        return parse_github_time(stamp) if stamp else None

    def unassign(self, number: int, assignees: list[str]) -> dict:
        return self._request(
            "PATCH",
            f"/repos/{self.repo}/issues/{number}",
            body={"assignees": assignees},
        )

    def _request(self, method: str, path: str, query: dict | None = None, body: dict | None = None):
        url = "https://api.github.com" + path
        if query:
            url += "?" + urllib.parse.urlencode(query)
        data = None if body is None else json.dumps(body).encode()
        headers = {
            "Accept": "application/vnd.github+json",
            "User-Agent": USER_AGENT,
            "X-GitHub-Api-Version": "2022-11-28",
        }
        if self.token:
            headers["Authorization"] = f"Bearer {self.token}"
        request = urllib.request.Request(url, data=data, headers=headers, method=method)
        try:
            with urllib.request.urlopen(request) as response:
                payload = response.read()
                return json.loads(payload) if payload else None
        except urllib.error.HTTPError as error:
            detail = error.read().decode("utf-8", errors="replace")
            raise GitHubError(error.code, f"{method} {path}: {error.code} {detail}") from error


class GitHubError(RuntimeError):
    def __init__(self, status: int, message: str):
        super().__init__(message)
        self.status = status


def _gh_auth_token() -> str | None:
    try:
        result = subprocess.run(
            ["gh", "auth", "token"],
            check=False,
            capture_output=True,
            text=True,
        )
    except OSError:
        return None
    token = (result.stdout or "").strip()
    return token or None


def parse_github_time(value: str) -> datetime:
    return datetime.strptime(value, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)


def apply_plan(github: GitHub, actions: list[dict]) -> dict:
    writes = {"create": 0, "update": 0, "unchanged": 0, "labels": 0}
    families = sorted({item["task"]["family"] for item in actions})
    github.ensure_label("roadmap", "5319e7", "Roadmap task from docs/roadmap/tasks.yaml")
    writes["labels"] += 1
    for family in families:
        github.ensure_label(
            f"family:{family}",
            "1d76db",
            f"Roadmap family {family}",
        )
        writes["labels"] += 1
    for item in actions:
        desired = item["desired"]
        if item["action"] == "create":
            github.create_issue(desired["title"], desired["body"], desired["labels"])
            writes["create"] += 1
        elif item["action"] == "update":
            github.update_issue(
                item["number"], desired["title"], desired["body"], desired["labels"]
            )
            writes["update"] += 1
        else:
            writes["unchanged"] += 1
    return writes


def last_assigned_at(events: list[dict], login: str) -> datetime | None:
    latest = None
    for event in events:
        if event.get("event") != "assigned":
            continue
        assignee = (event.get("assignee") or {}).get("login")
        if assignee != login:
            continue
        stamp = event.get("created_at")
        if not stamp:
            continue
        when = parse_github_time(stamp)
        if latest is None or when > latest:
            latest = when
    return latest


def plan_lapses(github: GitHub, tasks: list[dict], issues: list[dict], now: datetime) -> list[dict]:
    by_id = {task["id"]: task for task in tasks}
    lapses = []
    for issue in issues:
        if issue.get("pull_request") or issue.get("state") != "open":
            continue
        marker = issue_marker(issue)
        task = by_id.get(marker or "")
        if task is None:
            continue
        assignees = [a.get("login") for a in (issue.get("assignees") or []) if a.get("login")]
        if not assignees:
            continue
        pushed = github.branch_pushed_at(branch_name(task))
        events = github.list_events(issue["number"])
        stale = []
        for login in assignees:
            assigned_at = last_assigned_at(events, login)
            anchor = pushed or assigned_at
            if anchor is None:
                continue
            if now - anchor >= CLAIM_LAPSE and (pushed is None or now - pushed >= CLAIM_LAPSE):
                stale.append(login)
        if stale:
            remaining = [login for login in assignees if login not in stale]
            lapses.append(
                {
                    "id": task["id"],
                    "number": issue["number"],
                    "unassign": stale,
                    "remaining": remaining,
                    "branch": branch_name(task),
                }
            )
    return lapses


def format_lapses(lapses: list[dict], dry_run: bool) -> str:
    mode = "dry-run" if dry_run else "apply"
    lines = [f"{mode}: {len(lapses)} stale claims"]
    for item in lapses:
        names = ", ".join(item["unassign"])
        lines.append(
            f"lapse     {item['id']} #{item['number']}  unassign {names}  branch {item['branch']}"
        )
    if not lapses:
        lines.append("summary: 0 lapsed")
    else:
        lines.append(f"summary: {len(lapses)} lapsed")
    return "\n".join(lines) + "\n"


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tasks", type=Path, default=DEFAULT_TASKS, help="path to tasks.yaml")
    parser.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", DEFAULT_REPO))
    parser.add_argument("--dry-run", action="store_true", help="print issues; write nothing")
    parser.add_argument(
        "--against-github",
        action="store_true",
        help="with --dry-run, compare against existing GitHub issues",
    )
    parser.add_argument(
        "--lapse-claims",
        action="store_true",
        help="unassign claims with no branch push for 24 hours",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None, github: GitHub | None = None) -> int:
    args = parse_args(argv)
    tasks = load_tasks(args.tasks)
    need_github = (not args.dry_run) or args.against_github or args.lapse_claims
    client = github
    issues: list[dict] = []
    if need_github:
        client = client or GitHub(args.repo)
        issues = client.list_roadmap_issues()

    if args.lapse_claims:
        assert client is not None
        lapses = plan_lapses(client, tasks, issues, datetime.now(timezone.utc))
        sys.stdout.write(format_lapses(lapses, args.dry_run))
        if not args.dry_run:
            for item in lapses:
                client.unassign(item["number"], item["remaining"])
        return 0

    actions = plan_sync(tasks, issues)
    sys.stdout.write(format_plan(actions, args.dry_run or not need_github))
    if args.dry_run:
        return 0
    assert client is not None
    writes = apply_plan(client, actions)
    sys.stdout.write(
        "wrote: "
        f"{writes['create']} created, {writes['update']} updated, "
        f"{writes['unchanged']} unchanged\n"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
