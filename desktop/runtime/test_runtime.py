"""Exercise the private runtime protocol without a controller, provider or profile."""

import json
import os
from pathlib import Path
import select
import subprocess
import tempfile
import unittest
import venv


PROFILE = """
from pathlib import Path

class Profile:
    path = Path(__file__).with_name('settings')
    noca_enabled = True
    noca_auto_approve = True
    noca_approval_mode = 'auto'

    def load(self):
        self.finish_transfer()
        return True
"""


MANAGER = """
from pathlib import Path
import threading

from types import SimpleNamespace
from . import noca_direct
watchers = SimpleNamespace(parse_watch_command=lambda query: query == 'watch')
noca_numbers = SimpleNamespace(parse_number_command=lambda query: query == 'numbers',
                               parse_point_command=lambda query: False)
parse_window_lock_command = lambda query: False
print('unexpected console output')
root = Path(__file__).parent

class NocaManager:
    def __init__(self, profile):
        assert profile.noca_auto_approve is False
        assert profile.noca_approval_mode == 'always'
        self._lock = threading.Lock()

    def set_hud_pid_callback(self, callback):
        assert callback() > 1

    def start_task(self, text, *, auto_approve, include_context):
        assert not auto_approve and not include_context
        self._task = dict(status='running', task_id='test',
                          step_label='Inspecting', steps=[dict(label='Check target')])
        if text == 'error':
            self._task.update(status='failed', error='private details')
        if text in ('approval', 'missing', 'direct'):
            self.ask('approval')
            if text == 'missing':
                self._task['pending_request']['approvals'] = [dict(tool="computer", summary="short")]
            if text == 'direct':
                self._task['pending_request'].update(noca_direct._batch_target_preview(
                    [dict(action="click_control", ref="a"), dict(action="key_press", key="right")],
                    {}, {"a": {"label": "Green", "x": 15}}))

    def ask(self, kind):
        self._task.update(status='awaiting_input', pending_request=dict(
            kind=kind, id='one', detail='Review', hand_only=True,
            approvals=[dict(tool="first", args={"label": "A" * 210}),
                       dict(tool="second", args={"label": "B"})]))

    def approve(self, request, *, approve_all, from_voice):
        assert request == 'one' and not approve_all and not from_voice
        self.ask('question')

    def answer(self, request, text):
        assert request == 'one' and text == 'Yes'
        self._task.update(status='succeeded', conclusion='Verified')

    def deny(self, request):
        assert request == 'one'
        self._task.update(status='stopped')

    def pause_task(self, reason):
        self._task.update(status='paused', step_label='Paused', query='Original goal',
                          steps=[dict(status='completed', label='Finished step')])

    def resume_paused_task(self, text):
        self._task.update(status='running', step_label=text)

    def replan_task(self, text):
        self._task.update(status='running', step_label=text)

    def close(self):
        (root / 'closed').touch()
"""


class RuntimeTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name).resolve()
        venv.EnvBuilder(symlinks=True).create(root / ".venv")
        self.flow = root / "flow"
        self.flow.mkdir()
        for name, content in (("__init__", ""), ("profile", PROFILE),
                              ("noca", MANAGER), ("noca_direct", """
def _batch_target_preview(actions, geometry, refs):
    return {"label": "Green", "target_x": 15} if actions[0].get("ref") else {}
""")):
            (self.flow / f"{name}.py").write_text(content)
        script = Path(__file__).with_name("FlowRuntime.py")
        self.child = subprocess.Popen(
            [root / ".venv/bin/python", "-I", "-B", "-u", script, root],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
        self.addCleanup(self.cleanup)

    def cleanup(self):
        with self.child:
            if self.child.poll() is None:
                self.child.kill()

    def send(self, op, **kwargs):
        self.child.stdin.write((json.dumps(dict(op=op, **kwargs)) + "\n").encode())

    def receive(self, expected):
        self.assertTrue(select.select([self.child.stdout], [], [], 5)[0])
        event = json.loads(self.child.stdout.readline())
        self.assertEqual(event["event"], expected, event)
        return event

    def finished(self):
        self.assertEqual(self.child.wait(timeout=5), 0)
        self.assertEqual(self.child.stdout.read(), b"")
        self.assertTrue((self.flow / "closed").exists())

    @unittest.skipUnless(os.environ.get("FLOW_TEST_DESKTOP"), "requires Swift test executable")
    def test_swift_launch_from_mac_temp_directory(self):
        # Foundation can shorten /private/var to /var. The Python runtime
        # checks the canonical path and must still use this checkout's venv.
        subprocess.run([os.environ["FLOW_TEST_DESKTOP"], "runtime", self.flow.parent],
                       check=True, timeout=15)
        self.assertTrue((self.flow / "closed").exists())

    def test_manual_request_and_question(self):
        self.send("start", text="approval")
        first = self.receive("approval")["token"]
        self.send("approve", token="unrelated")
        self.send("approve", token=first)
        second = self.receive("question")["token"]
        self.assertNotEqual(first, second)
        self.send("answer", token=first, text="stale")
        self.send("answer", token=second, text="Yes")
        self.assertEqual(self.receive("result")["text"], "Verified")
        self.finished()

    def test_show_every_action(self):
        self.send("start", text="approval")
        event = self.receive("approval")
        self.assertIn("A" * 210, event["actions"][0]["details"])
        self.assertEqual("second", event["actions"][1]["name"])

    def test_direct_batch_includes_all_targets(self):
        self.send("start", text="direct")
        event = self.receive("approval")
        for value in ["click_control", "Green", "15", "key_press", "right"]:
            self.assertIn(value, json.dumps(event["actions"]))

    def test_incomplete_preview_fails_closed(self):
        self.send("start", text="missing")
        self.assertIn("preview", self.receive("error")["text"])
        self.finished()

    def test_deny(self):
        self.send("start", text="approval")
        self.send("deny", token=self.receive("approval")["token"])
        self.receive("cancelled")
        self.finished()

    def test_controls(self):
        self.send("start", text="go")
        self.assertEqual(self.receive("progress")["steps"], ["Check target"])
        self.send("pause")
        self.assertTrue(self.receive("progress")["paused"])
        self.send("resume", text="Continue")
        resumed = self.receive("progress")["text"]
        for value in ["Original goal", "Finished step", "Continue"]:
            self.assertIn(value, resumed)
        self.send("replan", text="Adjust")
        self.assertEqual(self.receive("progress")["text"], "Adjust")
        self.send("cancel")
        self.receive("cancelled")
        self.finished()

    def test_eof(self):
        self.send("start", text="approval")
        self.receive("approval")
        self.child.stdin.close()
        self.receive("cancelled")
        self.finished()

    def test_signal(self):
        self.send("start", text="go")
        self.receive("progress")
        self.child.terminate()
        self.receive("cancelled")
        self.finished()

    def test_error_is_private(self):
        self.send("start", text="error")
        self.assertNotIn("private details", self.receive("error")["text"])
        self.finished()

    def test_no_implicit_start(self):
        self.send("approve", token="unrelated")
        self.receive("error")
        self.assertFalse((self.flow / "closed").exists())

    def test_watcher(self):
        self.send("start", text="watch")
        self.assertIn("watchers", self.receive("error")["text"])
        self.finished()

    def test_numbers(self):
        self.send("start", text="numbers")
        self.assertIn("overlays", self.receive("error")["text"])
        self.finished()

    def test_untrusted_source(self):
        (self.flow / "noca.py").chmod(0o666)
        self.send("start", text="go")
        self.assertIn("trusted", self.receive("error")["text"])
        self.assertFalse((self.flow / "closed").exists())


if __name__ == "__main__":
    unittest.main()
