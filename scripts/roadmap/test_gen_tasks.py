"""Offline checks for the roadmap task generator. No GitHub writes."""

import importlib.util
import io
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "gen_tasks", Path(__file__).with_name("gen-tasks.py")
)
gen_tasks = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gen_tasks)

TASKS = Path(__file__).resolve().parents[2] / "docs" / "roadmap" / "tasks.yaml"


class FakeGitHub:
    def __init__(self):
        self.issues = []
        self.labels = {}
        self.next_number = 1
        self.writes = []

    def list_roadmap_issues(self):
        return [dict(issue) for issue in self.issues]

    def ensure_label(self, name, color, description):
        if name not in self.labels:
            self.labels[name] = {"name": name, "color": color, "description": description}
            self.writes.append(("label", name))

    def create_issue(self, title, body, labels):
        issue = {
            "number": self.next_number,
            "title": title,
            "body": body,
            "labels": [{"name": name} for name in labels],
            "state": "open",
            "assignees": [],
        }
        self.next_number += 1
        self.issues.append(issue)
        self.writes.append(("create", issue["number"]))
        return issue

    def update_issue(self, number, title, body, labels):
        for issue in self.issues:
            if issue["number"] == number:
                issue.update(
                    title=title,
                    body=body,
                    labels=[{"name": name} for name in labels],
                )
                self.writes.append(("update", number))
                return issue
        raise AssertionError(f"missing issue {number}")

    def list_events(self, number):
        return []

    def branch_pushed_at(self, branch):
        return None

    def unassign(self, number, assignees):
        self.writes.append(("unassign", number, tuple(assignees)))
        return {}


def run(argv, github=None):
    buf = io.StringIO()
    with redirect_stdout(buf):
        code = gen_tasks.main(argv, github=github)
    return code, buf.getvalue()


class TasksFileTests(unittest.TestCase):
    def test_tasks_yaml_has_required_fields_and_unique_ids(self):
        tasks = gen_tasks.load_tasks(TASKS)
        self.assertGreaterEqual(len(tasks), 900)
        ids = [task["id"] for task in tasks]
        self.assertEqual(len(ids), len(set(ids)))
        families = {task["family"] for task in tasks}
        for needed in ("P0", "P1", "A3", "C1"):
            self.assertIn(needed, families)
        p01 = next(task for task in tasks if task["id"] == "P0.1")
        self.assertEqual(
            p01["owned"],
            ["scripts/roadmap/gen-tasks.py", "docs/roadmap/tasks.yaml"],
        )
        a3 = next(task for task in tasks if task["id"] == "A3.entity.get_position")
        self.assertEqual(a3["owned"], ["project/tests/api/entity_get_position.lua"])

    def test_duplicate_ids_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "tasks.yaml"
            path.write_text(
                "tasks:\n"
                "  - family: P0\n    id: P0.1\n    title: One\n"
                "    owned: [a]\n    check: done\n    size: S\n"
                "  - family: P0\n    id: P0.1\n    title: Two\n"
                "    owned: [b]\n    check: done\n    size: S\n"
            )
            with self.assertRaises(SystemExit):
                gen_tasks.load_tasks(path)


class DryRunTests(unittest.TestCase):
    def test_dry_run_prints_issues_and_is_stable(self):
        code1, out1 = run(["--dry-run", "--tasks", str(TASKS)])
        code2, out2 = run(["--dry-run", "--tasks", str(TASKS)])
        self.assertEqual(code1, 0)
        self.assertEqual(code2, 0)
        self.assertEqual(out1, out2)
        self.assertIn("[P0.1] Task board", out1)
        self.assertIn("[P0.2] Agent brief", out1)
        self.assertIn("[A3.entity.get_position]", out1)
        self.assertIn("labels: roadmap, family:A3", out1)
        self.assertIn("summary:", out1)
        self.assertNotIn("wrote:", out1)


class ApplyIdempotencyTests(unittest.TestCase):
    def test_second_apply_changes_nothing(self):
        github = FakeGitHub()
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "tasks.yaml"
            path.write_text(
                "tasks:\n"
                "  - family: A3\n"
                "    id: A3.entity.get_position\n"
                "    title: Conformance tests for entity.get_position\n"
                "    owned:\n"
                "      - project/tests/api/entity_get_position.lua\n"
                "    check: naive test passes\n"
                "    size: S\n"
            )
            code1, out1 = run(["--tasks", str(path)], github=github)
            self.assertEqual(code1, 0)
            self.assertIn("create", out1)
            self.assertEqual(len(github.issues), 1)
            first_writes = list(github.writes)
            self.assertTrue(any(item[0] == "create" for item in first_writes))

            github.writes.clear()
            code2, out2 = run(["--tasks", str(path)], github=github)
            self.assertEqual(code2, 0)
            self.assertIn("unchanged", out2)
            self.assertIn("0 created, 0 updated, 1 unchanged", out2)
            self.assertEqual(github.writes, [])
            self.assertEqual(len(github.issues), 1)

            github.issues[0]["title"] = "stale title"
            github.writes.clear()
            code3, out3 = run(["--tasks", str(path)], github=github)
            self.assertEqual(code3, 0)
            self.assertIn("update", out3)
            self.assertEqual(github.writes, [("update", 1)])
            self.assertEqual(
                github.issues[0]["title"],
                "[A3.entity.get_position] Conformance tests for entity.get_position",
            )


if __name__ == "__main__":
    unittest.main()
