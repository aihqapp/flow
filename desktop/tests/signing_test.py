"""Check CI signer isolation without issuing a keychain command."""
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import call, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import sign


class SigningTests(unittest.TestCase):
    @patch.object(sign.time, "sleep")
    @patch.object(sign, "check_identity")
    @patch.object(sign.subprocess, "run")
    def test_lookup_rechecks_same_pin_with_same_command(self, run, check, sleep):
        import subprocess
        run.side_effect = [subprocess.CompletedProcess([], 1, stderr=b"abc: no identity found\n"),
                           subprocess.CompletedProcess([], 0)]
        sign.sign_component("staged", "app", "abc")
        check.assert_called_once_with("abc")
        self.assertEqual(run.call_count, 2)
        self.assertEqual(run.call_args_list[0], run.call_args_list[1])
        sleep.assert_called_once()

    def test_user_and_self_hosted_builds_leave_search_list_alone(self):
        for env in ({}, {"GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "self-hosted"},
                    {"RUNNER_ENVIRONMENT": "github-hosted"}):
            with patch.dict(os.environ, env, clear=True), patch.object(sign, "subprocess") as shell:
                with sign.signing_search():
                    pass
                self.assertEqual(shell.mock_calls, [])

    def test_hosted_signer_restores_list_even_if_signing_fails(self):
        env = {"GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "github-hosted"}
        with patch.dict(os.environ, env, clear=True), patch.object(sign, "subprocess") as shell:
            shell.check_output.return_value = '    "/tmp/one chain"\n    "/tmp/another"\n'
            with self.assertRaisesRegex(ValueError, "test failure"):
                with sign.signing_search():
                    raise ValueError("test failure")
            command = [sign.SECURITY, "list-keychains", "-d", "user", "-s"]
            self.assertEqual(shell.run.call_args_list, [
                call([*command, sign.CHAIN], check=True, capture_output=True),
                call([*command, "/tmp/one chain", "/tmp/another"], check=True, capture_output=True),
            ])


if __name__ == "__main__":
    unittest.main()
