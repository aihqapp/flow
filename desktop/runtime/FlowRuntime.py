"""One approved task per process. The caller must trust the checkout AND its venv
before launching that interpreter. No imports from a project named in task text.
"""

import json
import os
from pathlib import Path
import queue
import secrets
import signal
import sys
import threading


class UserError(Exception):
    """Only bridge-defined messages may cross the error channel."""


def attach_action_details(direct):
    # The original direct runner normally reduces the action array to a
    # short caption and one target. Enrich the request at that boundary,
    # in this disposable interpreter only. Never change the action array.
    preview = direct._batch_target_preview

    def complete_preview(actions, geometry, ax_ref_map):
        result = preview(actions, geometry, ax_ref_map)
        result["flow_actions"] = [
            dict(action=dict(action), target=preview([action], geometry, ax_ref_map))
            for action in actions
        ]
        return result

    direct._batch_target_preview = complete_preview


def describe_batch(pending):
    invalid = UserError("Cannot preview all proposed actions. Task stopped.")
    direct = "flow_actions" in pending
    actions = pending.get("flow_actions" if direct else "approvals")
    if not isinstance(actions, list) or not actions:
        raise invalid
    rows = []
    for entry in actions:
        if not isinstance(entry, dict):
            raise invalid
        if direct:
            action, target = entry.get("action"), entry.get("target")
            if not isinstance(action, dict) or not action.get("action") or not isinstance(target, dict):
                raise invalid
            name = action["action"]
            details = {key: value for key, value in action.items() if key != "action"}
            if target:
                for field, value in target.items():
                    if field in details and details[field] != value:
                        raise invalid
                    details[field] = value
        else:
            name = entry.get("tool") or entry.get("profile")
            details = entry.get("args")
            if not isinstance(name, str) or not name or details is None:
                raise invalid
        # Keep newlines, quotes and controls escaped so one action cannot
        # visually introduce another row. Never truncate a reviewed command.
        if not isinstance(name, str) or not name.isprintable():
            raise invalid
        if not isinstance(details, dict):
            details = {"arguments": details}
        fields = []
        for key, value in details.items():
            if not key.isprintable():
                raise invalid
            rendered = json.dumps(value, ensure_ascii=False, allow_nan=False)
            fields.append(f"{key}  {rendered}")
        rows.append(dict(name=name, details="\n".join(fields)))
    if len(json.dumps(rows).encode()) > 32768:
        raise invalid
    return rows


def load_manager(root):
    if (not root.is_absolute() or root.resolve(strict=True) != root
            or Path(sys.prefix).resolve(strict=True) != root / ".venv" or not sys.flags.isolated):
        raise UserError("Select the original Flow checkout with its own virtual environment.")
    for entry in ("", ".venv", ".venv/bin", "flow", "flow/__init__.py",
                  "flow/profile.py", "flow/noca.py", "flow/noca_direct.py"):
        path = root / entry
        info = path.stat()
        if path.is_symlink() or info.st_uid != os.getuid() or info.st_mode & 0o022:
            raise UserError("Choose a trusted Flow checkout writable only by you.")

    sys.path.insert(0, str(root))
    from flow import noca, noca_direct, profile

    for module in (noca, noca_direct, profile):
        if Path(module.__file__).resolve().parent != root / "flow":
            raise UserError("Flow loaded from an unexpected location.")

    attach_action_details(noca_direct)

    class ReadOnlyProfile(profile.Profile):
        def finish_transfer(self):
            # Profile.load normally completes pending writes from other devices.
            if self.path.with_suffix(".transfer").exists():
                raise UserError("Finish the pending profile transfer in Flow first.")

        def save(self, *args, **kwargs):
            raise UserError("Change Computer Use settings in the original Flow app.")

    settings = ReadOnlyProfile()
    if not settings.load() or not settings.noca_enabled:
        raise UserError("Enable Computer Use in the original Flow app first.")
    settings.noca_auto_approve = False
    settings.noca_approval_mode = "always"
    settings.noca_debug_log = False

    class SingleTaskManager(noca.NocaManager):
        def current_task(self):
            # Keep version-specific internals in this adapter. The full
            # snapshot reads credentials on every poll for remote models.
            with self._lock:
                return dict(self._task or {})

        def start_task(self, query, **options):
            if (noca.watchers.parse_watch_command(query)
                    or noca.noca_numbers.parse_number_command(query)
                    or noca.noca_numbers.parse_point_command(query)
                    or noca.parse_window_lock_command(query)):
                raise UserError("Use the original Flow app for watchers, overlays or window locks.")
            return super().start_task(query, **options)

    manager = SingleTaskManager(profile=settings)
    manager.set_hud_pid_callback(lambda: os.getppid())
    return manager


def label(value, limit=300):
    return " ".join(value.split())[:limit] if isinstance(value, str) else ""


def failure(message):
    # Raw errors may include provider replies, terminal output or local paths.
    if message.startswith("Privacy Shield"):
        return "Flow’s Privacy Shield blocked this task."
    if message.startswith(("No local model", "Add an API key")):
        return "Check the model and provider in Flow’s Agents & Models settings."
    if message.startswith("Install NOCA"):
        return "Install the Computer Use controllers in the original Flow app."
    return "Flow could not finish the task. Check the model, controller and Mac permissions."


class Task:
    def __init__(self, manager, emit):
        self.manager = manager
        self.emit = emit
        self.previous = None
        self.prompt = None

    def update(self):
        task = self.manager.current_task()
        status = task.get("status")
        if status == "succeeded":
            return "result", label(task.get("conclusion"), 8000) or "Done."
        if status == "stopped":
            return "cancelled", "Stopped."
        if status == "failed":
            return "error", failure(label(task.get("error")))
        if status not in ("planning", "running", "paused", "awaiting_input"):
            raise UserError("Unexpected task state. Check the original Flow version.")

        steps = [label(s.get("label"), 160) for s in task.get("steps", []) if isinstance(s, dict)]
        progress = dict(text=label(task.get("step_label")) or "Working…",
                        steps=[s for s in steps if s][-20:], paused=status == "paused")
        if status != "awaiting_input":
            if self.prompt or self.previous != progress:
                self.emit("progress", **progress)
                self.previous = progress
            self.prompt = None
            return

        pending = task.get("pending_request") or {}
        kind, request = pending.get("kind"), pending.get("id")
        parts = [label(pending.get(field), 1200)
                 for field in ("title", "detail", "question", "label")]
        text = "\n".join(dict.fromkeys(filter(None, parts)))
        if kind not in ("approval", "question") or not request or not text:
            raise UserError("Flow returned an incomplete request. Task stopped.")
        actions = describe_batch(pending) if kind == "approval" else []
        if actions:
            text = label(pending.get("detail"), 1200) or text
        key = (task["task_id"], kind, request, text, actions)
        if not self.prompt or key != self.prompt[0]:
            token = secrets.token_hex(16)
            self.prompt = key, token
            self.emit(kind, token=token, text=text, actions=actions)

    def command(self, message):
        op = message.get("op")
        text = message.get("text", "")
        if not isinstance(text, str):
            raise UserError("Invalid task input.")
        text = text.strip()
        task = self.manager.current_task()
        status = task.get("status")
        if op == "pause" and status in ("planning", "running", "awaiting_input"):
            self.manager.pause_task(reason="user")
        elif op == "resume" and status == "paused":
            # An argument redirects the original engine to a *new* goal.
            # Retain the previous goal and completed work when steering.
            if text:
                goal = task.get("query")
                if not isinstance(goal, str) or not goal.strip():
                    raise UserError("The paused task is unavailable. Start a new task.")
                done = [s.get("label") or s.get("id") for s in task.get("steps") or []
                        if isinstance(s, dict) and s.get("status") == "completed"]
                text = (f"{goal}\nRecheck the screen before continuing. "
                        f"Already completed: {json.dumps(done, ensure_ascii=False)}.\n"
                        f"Updated instructions: {text}")
            self.manager.resume_paused_task(text)
        elif op == "replan" and text and status in ("planning", "running", "awaiting_input"):
            self.manager.replan_task(text)
        elif self.prompt and status == "awaiting_input" and self.prompt[1] == message.get("token"):
            (_, kind, request, _, _), _ = self.prompt
            self.prompt = None
            if kind == "approval" and op == "approve":
                self.manager.approve(request, approve_all=False, from_voice=False)
            elif kind == "approval" and op == "deny":
                self.manager.deny(request)
            elif kind == "question" and op == "answer" and text:
                self.manager.answer(request, text)


def read_commands(stream, inbox, stopped):
    try:
        while line := stream.readline(65537):
            if len(line) > 65536 or not line.endswith(b"\n"):
                break
            command = json.loads(line)
            if not isinstance(command, dict) or command.get("op") == "cancel":
                break
            inbox.put_nowait(command)
    finally:
        stopped.set()


def run(factory, emit, inbox, stopped):
    manager = None
    try:
        while not stopped.is_set():
            try:
                command = inbox.get(timeout=0.1)
            except queue.Empty:
                command = None
            if stopped.is_set():
                break
            if manager is None:
                if command is None:
                    continue
                text = command.get("text")
                if command.get("op") != "start" or not isinstance(text, str) or not text.strip():
                    raise UserError("Start with an approved task.")
                manager = factory()
                if stopped.is_set():
                    break
                task = Task(manager, emit)
                manager.start_task(text.strip(), auto_approve=False, include_context=False)
            else:
                done = task.update()
                if done:
                    return done
                if command:
                    task.command(command)
        return "cancelled", "Stopped."
    finally:
        if manager is not None:
            stopped.set()  # Bound cleanup even after normal completion.
            manager.close()  # Includes stop_task, modifier release and service cleanup.
            # The agent's final stop command runs on a daemon thread.
            for worker in threading.enumerate():
                if worker.name.startswith("noca-stop-"):
                    worker.join(timeout=1.5)


def main():
    if os.getpgrp() != os.getpid():
        os.setpgid(0, 0)
    # A child process or a print from the engine must never consume commands
    # or impersonate an event. Only this adapter has the private pipes.
    source = os.fdopen(os.dup(0), "rb")
    sink = os.fdopen(os.dup(1), "w", encoding="utf-8")
    with open(os.devnull, "r+b") as null:
        for fd in (0, 1, 2):
            os.dup2(null.fileno(), fd)

    def emit(event, **fields):
        print(json.dumps(dict(event=event, **fields)), file=sink, flush=True)

    stopped = threading.Event()
    inbox = queue.Queue(maxsize=32)
    for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(sig, lambda *_: stopped.set())

    def watchdog():
        stopped.wait()
        # A blocked controller or unresponsive provider must not outlive Stop.
        threading.Event().wait(5)
        os.killpg(os.getpid(), signal.SIGKILL)

    threading.Thread(target=watchdog, daemon=True).start()
    threading.Thread(target=read_commands, args=(source, inbox, stopped), daemon=True).start()
    try:
        event, text = run(lambda: load_manager(Path(sys.argv[1])), emit, inbox, stopped)
    except UserError as error:
        event, text = "error", str(error)
    except Exception:
        event, text = "error", failure("")
    try:
        emit(event, text=text)
    finally:
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        os.killpg(os.getpid(), signal.SIGTERM)
        os._exit(0)


if __name__ == "__main__":
    main()
