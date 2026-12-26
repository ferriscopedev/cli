import base64
import http.server
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.parse
import urllib.request
import uuid

ROOT = Path(__file__).resolve().parents[1]
API_DIR = Path(os.environ.get("FERRISCOPE_API_DIR", ROOT.parent / "api")).resolve()
DATABASE_URL = os.environ.get(
    "FERRISCOPE_E2E_DATABASE_URL",
    "postgres://postgres:password1234@127.0.0.1:5433/data_cli_e2e",
)
REDIS_URL = os.environ.get("FERRISCOPE_E2E_REDIS_URL", "redis://127.0.0.1:6379/14")
PROGRAM_ID = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"


class StorageHandler(http.server.BaseHTTPRequestHandler):
    objects = {}

    def log_message(self, *_args):
        pass

    def do_PUT(self):
        length = int(self.headers.get("Content-Length", "0"))
        self.__class__.objects[self.path] = self.rfile.read(length)
        self.send_response(200)
        self.send_header("ETag", '"e2e"')
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_GET(self):
        body = self.__class__.objects.get(self.path)
        if body is None:
            matches = [value for key, value in self.__class__.objects.items() if key.endswith(self.path)]
            body = matches[0] if matches else None
        if body is None:
            self.send_response(404)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_DELETE(self):
        self.__class__.objects.pop(self.path, None)
        self.send_response(204)
        self.send_header("Content-Length", "0")
        self.end_headers()


class RpcHandler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        request = json.loads(self.rfile.read(length))
        if request.get("method") == "getVersion":
            result = {"solana-core": "3.1.5", "feature-set": 1}
        else:
            encoded = base64.b64encode(b"\x7fELF-e2e-program").decode()
            result = {
                "context": {"slot": 1},
                "value": {
                    "data": [encoded, "base64"],
                    "executable": True,
                    "lamports": 1,
                    "owner": "11111111111111111111111111111111",
                    "rentEpoch": 0,
                },
            }
        body = json.dumps({"jsonrpc": "2.0", "id": request.get("id", 1), "result": result}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def request_json(url, method="GET", token=None, body=None):
    headers = {}
    data = None
    if token:
        headers["Authorization"] = f"Bearer {token}"
    if body is not None:
        headers["Content-Type"] = "application/json"
        data = json.dumps(body).encode()
    request = urllib.request.Request(url, method=method, headers=headers, data=data)
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            payload = response.read()
            return response.status, json.loads(payload) if payload else None
    except urllib.error.HTTPError as error:
        payload = error.read()
        value = json.loads(payload) if payload else None
        return error.code, value


def ensure_database():
    parsed = urllib.parse.urlsplit(DATABASE_URL)
    database = parsed.path.lstrip("/")
    if not database or not database.replace("_", "").isalnum():
        raise ValueError("E2E database name must contain only letters, numbers, and underscores")
    admin_url = parsed._replace(path="/postgres").geturl()
    exists = subprocess.run(
        ["psql", admin_url, "-tAc", f"SELECT 1 FROM pg_database WHERE datname='{database}'"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()
    if exists != "1":
        subprocess.run(
            ["psql", admin_url, "-v", "ON_ERROR_STOP=1", "-c", f'CREATE DATABASE "{database}"'],
            check=True,
        )


class CliApiE2ETest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temporary = tempfile.TemporaryDirectory(prefix="ferriscope-cli-e2e-")
        cls.work = Path(cls.temporary.name)
        cls.api_process = None
        cls.storage_server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), StorageHandler)
        cls.rpc_server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), RpcHandler)
        cls.storage_thread = threading.Thread(target=cls.storage_server.serve_forever, daemon=True)
        cls.rpc_thread = threading.Thread(target=cls.rpc_server.serve_forever, daemon=True)
        cls.storage_thread.start()
        cls.rpc_thread.start()
        cls.storage_url = f"http://127.0.0.1:{cls.storage_server.server_port}"
        cls.rpc_url = f"http://127.0.0.1:{cls.rpc_server.server_port}"

        subprocess.run(["docker-compose", "up", "-d", "db", "redis"], cwd=API_DIR, check=True)
        ensure_database()
        subprocess.run(
            ["sea-orm-cli", "migrate", "up", "-u", DATABASE_URL],
            cwd=API_DIR,
            check=True,
            stdout=subprocess.DEVNULL,
        )
        subprocess.run(["cargo", "build", "--bin", "ferriscope"], cwd=ROOT, check=True)
        subprocess.run(["cargo", "build", "--bin", "api"], cwd=API_DIR, check=True)

        cls.api_port = free_port()
        cls.api_url = f"http://127.0.0.1:{cls.api_port}"
        api_log = (cls.work / "api.log").open("wb")
        cls.api_log = api_log
        environment = os.environ.copy()
        environment.update(
            {
                "DATABASE_URL": DATABASE_URL,
                "REDIS_URL": REDIS_URL,
                "SERVER_HOST": "127.0.0.1",
                "SERVER_PORT": str(cls.api_port),
                "JWT_SECRET": "ferriscope-cli-e2e-secret",
                "JWT_EXPIRATION": "3600",
                "APP_ENV": "test",
                "BETA_PLAN": "false",
                "ADMIN_API_KEY": "",
                "SCANNER_BINARY_PATH": "/bin/false",
                "PROGRAM_WATCH_POLL_INTERVAL_SECONDS": "60",
                "ACCOUNT_WATCH_POLL_INTERVAL_SECONDS": "60",
                "UPLOADS_DIR": str(cls.work / "uploads"),
                "B2_ENDPOINT_URL": cls.storage_url,
                "B2_BUCKET_NAME": "e2e-reports",
                "B2_APPLICATION_KEY_ID": "e2e-key-id",
                "B2_APPLICATION_KEY": "e2e-key",
                "STRIPE_SECRET_KEY": "sk_test_e2e",
                "STRIPE_WEBHOOK_SECRET": "whsec_e2e",
                "RESEND_API_KEY": "",
                "GITHUB_APP_ID": "",
                "GITHUB_APP_PRIVATE_KEY": "",
                "CHROME_BIN": os.environ.get("CHROME_BIN", ""),
            }
        )
        cls.api_process = subprocess.Popen(
            [str(API_DIR / "target" / "debug" / "api")],
            cwd=API_DIR,
            env=environment,
            stdout=api_log,
            stderr=subprocess.STDOUT,
        )
        deadline = time.time() + 60
        while time.time() < deadline:
            if cls.api_process.poll() is not None:
                raise RuntimeError(f"API exited during startup; see {cls.work / 'api.log'}")
            try:
                with urllib.request.urlopen(f"{cls.api_url}/health", timeout=1) as response:
                    if response.status == 200:
                        break
            except Exception:
                time.sleep(0.25)
        else:
            raise RuntimeError("API did not become healthy")

        suffix = uuid.uuid4().hex
        status, registration = request_json(
            f"{cls.api_url}/api/auth/register",
            "POST",
            body={
                "email": f"cli-e2e-{suffix}@example.com",
                "firstname": "CLI",
                "lastname": "E2E",
                "username": f"cli_e2e_{suffix}",
                "password": "TestPassword123!",
            },
        )
        assert status == 200, registration
        cls.token = registration["token"]
        cls.user_id = registration["user"]["id"]
        status, current_user = request_json(f"{cls.api_url}/api/auth/me", token=cls.token)
        assert status == 200, current_user
        cls.org_id = current_user["active_org"]["id"]
        cls.sql(
            f"UPDATE organization SET plan='business', seat_count=10, subscription_status='active' "
            f"WHERE id='{cls.org_id}'"
        )
        status, key = request_json(
            f"{cls.api_url}/api/user/keys",
            "POST",
            cls.token,
            {"name": "CLI e2e", "org_id": cls.org_id, "permissions": "readwrite"},
        )
        assert status == 200, key
        cls.api_key = key["key"]
        cls.config_dir = cls.work / "config"

    @classmethod
    def tearDownClass(cls):
        if getattr(cls, "api_process", None) is not None and cls.api_process.poll() is None:
            cls.api_process.terminate()
            try:
                cls.api_process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                cls.api_process.kill()
                cls.api_process.wait()
        if hasattr(cls, "api_log"):
            cls.api_log.close()
        if hasattr(cls, "storage_server"):
            cls.storage_server.shutdown()
            cls.storage_server.server_close()
            cls.rpc_server.shutdown()
            cls.rpc_server.server_close()
            cls.storage_thread.join()
            cls.rpc_thread.join()
        if hasattr(cls, "temporary"):
            cls.temporary.cleanup()

    @classmethod
    def sql(cls, statement):
        subprocess.run(
            ["psql", DATABASE_URL, "-v", "ON_ERROR_STOP=1", "-q", "-c", statement],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )

    @classmethod
    def cli(cls, *arguments, expected=0, input_text=None, key="default"):
        environment = os.environ.copy()
        environment.update(
            {
                "FERRISCOPE_API_URL": cls.api_url,
                "FERRISCOPE_CONFIG_DIR": str(cls.config_dir),
                "NO_COLOR": "1",
            }
        )
        for name in ["FERRISCOPE_API_KEY_FILE", "FERRISCOPE_OUTPUT", "FERRISCOPE_PROFILE"]:
            environment.pop(name, None)
        if key == "default":
            environment["FERRISCOPE_API_KEY"] = cls.api_key
        elif key is None:
            environment.pop("FERRISCOPE_API_KEY", None)
        else:
            environment["FERRISCOPE_API_KEY"] = key
        result = subprocess.run(
            [str(ROOT / "target" / "debug" / "ferriscope"), *map(str, arguments)],
            input=input_text,
            text=True,
            capture_output=True,
            env=environment,
            timeout=60,
        )
        if result.returncode != expected:
            raise AssertionError(
                f"command {arguments} returned {result.returncode}, expected {expected}\n"
                f"stdout: {result.stdout}\nstderr: {result.stderr}"
            )
        return result

    @classmethod
    def cli_json(cls, *arguments, expected=0, key="default"):
        result = cls.cli(*arguments, "--output", "json", expected=expected, key=key)
        return json.loads(result.stdout)

    @classmethod
    def seed_scan(cls, name="e2e-report", score=92):
        scan_id = str(uuid.uuid4())
        summary = json.dumps({"critical": 0, "high": 1, "medium": 0, "low": 0, "info": 0})
        cls.sql(
            "INSERT INTO scan (id,user_id,org_id,name,program_id,cluster,rpc_url,status,progress,score,"
            "findings_summary,report_storage_key,include_dependencies,created_at,updated_at,completed_at) VALUES "
            f"('{scan_id}','{cls.user_id}','{cls.org_id}','{name}','{PROGRAM_ID}','custom','{cls.rpc_url}',"
            f"'completed',100,{score},'{summary}'::jsonb,'reports/{scan_id}.json',true,NOW(),NOW(),NOW())"
        )
        report = {
            "program_id": PROGRAM_ID,
            "owner": "11111111111111111111111111111111",
            "executable": True,
            "data_len": 16,
            "findings_count": 1,
            "active_findings_count": 1,
            "findings": [
                {
                    "id": "unsafe-arithmetic",
                    "name": "Unsafe arithmetic",
                    "severity": "high",
                    "category": "security",
                    "description": "Arithmetic overflow is possible.",
                    "remediation": "Use checked arithmetic.",
                    "confidence": 90,
                    "file_path": "src/lib.rs",
                    "line": 42,
                }
            ],
        }
        StorageHandler.objects[f"/e2e-reports/reports/{scan_id}.json"] = json.dumps(report).encode()
        return scan_id

    @classmethod
    def seed_finding(cls, scan_id):
        finding_id = str(uuid.uuid4())
        cls.sql(
            "INSERT INTO project_finding (id,org_id,project_key,signature_hash,finding_name,file_path,line_number,"
            "category,severity,status,disposition,review_state,assessment_version,first_seen_scan_id,last_seen_scan_id,"
            "first_seen_at,last_seen_at,occurrence_count,regressed,created_at,updated_at) VALUES "
            f"('{finding_id}','{cls.org_id}','{PROGRAM_ID}','unsafe-arithmetic','Unsafe arithmetic','src/lib.rs',42,"
            f"'security','high','open','open','current',1,'{scan_id}','{scan_id}',NOW(),NOW(),1,false,NOW(),NOW())"
        )
        cls.sql(
            "INSERT INTO finding_occurrence (id,project_finding_id,scan_id,finding_id,created_at) VALUES "
            f"('{uuid.uuid4()}','{finding_id}','{scan_id}','unsafe-arithmetic',NOW())"
        )
        return finding_id

    def test_real_api_workflows(self):
        session = self.cli_json("auth", "status", "--verify")
        self.assertEqual(session["session"]["organization"]["id"], self.org_id)
        self.assertEqual(self.cli_json("org", "show")["organization"]["id"], self.org_id)
        self.assertEqual(self.cli_json("user", "show")["id"], self.user_id)
        self.assertIn("monthly_quota_seconds", self.cli_json("usage", "show"))

        updated_user = self.cli_json("user", "update", "--job-title", "Security Engineer")
        self.assertEqual(updated_user["job_title"], "Security Engineer")
        avatar = self.work / "avatar.png"
        avatar.write_bytes(base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="))
        self.assertIn("avatar_url", self.cli_json("user", "upload-avatar", avatar))

        organization = self.cli_json("org", "create", "--name", "CLI E2E Managed Org")
        managed_org = organization["id"]
        self.cli_json("org", "update", managed_org, "--name", "CLI E2E Renamed Org")
        self.assertTrue(any(org["id"] == managed_org for org in self.cli_json("org", "list")))
        self.cli("org", "members", managed_org, "--output", "json")
        self.cli("org", "delete", managed_org, "--yes")

        keys = self.cli_json("keys", "list")
        self.assertGreaterEqual(keys["total"], 1)
        read_key = self.cli_json("keys", "create", "--name", "Read-only e2e", "--permissions", "read")
        self.cli("scans", "list", "--output", "json", key=read_key["key"])
        self.cli(
            "schedules", "create", "--name", "forbidden", "--repo", "https://github.com/acme/protocol",
            "--daily-at", "02:00", expected=3, key=read_key["key"],
        )
        self.cli("keys", "revoke", read_key["id"])
        self.cli("keys", "reactivate", read_key["id"])
        self.cli("keys", "delete", read_key["id"], "--yes")

        schedule = self.cli_json(
            "schedules", "create", "--name", "nightly-e2e", "--repo", "https://github.com/acme/protocol",
            "--branch", "main", "--daily-at", "02:00",
        )
        schedule_id = schedule["id"]
        schedule = self.cli_json(
            "schedules", "update", schedule_id, "--program-id", PROGRAM_ID, "--cluster", "devnet",
        )
        self.assertEqual(schedule["program_id"], PROGRAM_ID)
        self.assertIsNone(schedule["repo_url"])
        self.assertFalse(self.cli_json("schedules", "pause", schedule_id)["is_active"])
        self.assertTrue(self.cli_json("schedules", "resume", schedule_id)["is_active"])
        self.cli_json("schedules", "list", "--all")
        self.cli("schedules", "delete", schedule_id, "--yes")

        created_scan = self.cli_json(
            "scans", "create", "--name", "e2e-live-create", "--program-id", PROGRAM_ID,
            "--cluster", "custom", "--rpc-url", self.rpc_url,
        )
        self.assertIn(created_scan["status"], ["queued", "running", "failed"])
        self.cli("scans", "delete", created_scan["id"], "--yes")

        scan_id = self.seed_scan()
        self.assertEqual(self.cli_json("scans", "get", scan_id)["score"], 92)
        self.assertEqual(self.cli_json("scans", "wait", scan_id)["status"], "completed")
        gate = self.cli("scans", "wait", scan_id, "--fail-on-severity", "high", "--output", "json", expected=1)
        self.assertEqual(json.loads(gate.stdout)["id"], scan_id)
        self.assertIn("findings", self.cli_json("scans", "report", scan_id)["report"])
        self.assertEqual(self.cli_json("scans", "stats")["completed_audits"], 1)
        self.assertIn("data", self.cli_json("scans", "trends", "--granularity", "day"))
        self.assertTrue(any(project["project_id"] == PROGRAM_ID for project in self.cli_json("scans", "projects")["projects"]))
        exported = self.work / "report.sarif"
        self.cli("scans", "export", scan_id, "--format", "sarif", "--to", exported)
        self.assertEqual(json.loads(exported.read_text())["version"], "2.1.0")

        finding_id = self.seed_finding(scan_id)
        self.assertEqual(self.cli_json("scans", "findings", scan_id)["total"], 1)
        self.assertEqual(self.cli_json("findings", "summary")["total"], 1)
        self.assertIn("security", self.cli_json("findings", "categories")["categories"])
        self.assertIn(PROGRAM_ID, self.cli_json("findings", "project-keys")["project_keys"])
        assigned = self.cli_json("findings", "assign", finding_id, "--user-id", self.user_id)
        self.assertEqual(assigned["assignee"]["id"], self.user_id)
        reviewed = self.cli_json(
            "findings", "review", finding_id, "accepted-risk", "--note", "Compensating controls are documented.",
            "--reason-code", "compensating_control", "--evidence", "ticket=SEC-123",
            "--expires-at", "2099-01-01T00:00:00Z", "--expected-version", "1",
        )
        self.assertEqual(reviewed["disposition"], "accepted_risk")
        self.assertEqual(reviewed["assessment_version"], 2)
        self.assertIn("title", self.cli_json("findings", "preview-github-issue", finding_id))
        self.assertIn("title", self.cli_json("findings", "preview-linear-issue", finding_id))

        status = self.cli_json("scans", "set-finding-status", scan_id, "unsafe-arithmetic", "acknowledged", "--note", "reviewed")
        self.assertEqual(status["status"], "acknowledged")
        self.assertEqual(self.cli_json("scans", "statuses", scan_id)["statuses"][0]["status"], "acknowledged")
        self.cli("scans", "clear-finding-status", scan_id, "unsafe-arithmetic", "--yes")

        link = self.cli_json("scans", "share", scan_id, "--expires-in-hours", "2")
        self.assertEqual(self.cli_json("scans", "share-get", scan_id)["slug"], link["slug"])
        self.cli("scans", "unshare", scan_id, "--yes")
        rerun = self.cli_json("scans", "rerun", scan_id)
        self.assertIn(rerun["status"], ["queued", "running"])
        self.cli("scans", "delete", scan_id, "--yes")

        extra_scan = self.seed_scan("e2e-bulk")
        self.cli("scans", "bulk-delete", extra_scan, "--yes")

        monitor = self.cli_json(
            "monitors", "create", "--program-id", PROGRAM_ID, "--cluster", "custom",
            "--rpc-url", self.rpc_url, "--name", "e2e-monitor",
        )
        monitor_id = monitor["id"]
        self.assertIsNone(monitor["last_audited_bytecode_hash"])
        self.assertEqual(monitor["poll_interval_seconds"], 60)
        self.assertEqual(self.cli_json("monitors", "update", monitor_id, "--name", "renamed")["name"], "renamed")
        self.assertFalse(self.cli_json("monitors", "pause", monitor_id)["is_active"])
        self.assertTrue(self.cli_json("monitors", "resume", monitor_id)["is_active"])
        self.assertEqual(self.cli_json("monitors", "get", monitor_id)["program_id"], PROGRAM_ID)
        self.cli_json("monitors", "list", "--all")
        program_rule = self.cli_json(
            "alert-rules", "create", "--name", "e2e-program-watch", "--event-types", "program.changed",
            "--channels", '{"in_app":true}', "--filters", json.dumps({"monitored_program_ids": [monitor_id]}),
        )
        linked_program_rules = self.cli_json("monitors", "alert-rules", monitor_id)
        self.assertEqual([rule["id"] for rule in linked_program_rules], [program_rule["id"]])
        self.cli("alert-rules", "delete", program_rule["id"], "--yes")
        self.cli("monitors", "delete", monitor_id, "--yes")

        preview = self.cli_json(
            "account-watch", "preview", "--address", PROGRAM_ID, "--cluster", "custom",
            "--rpc-url", self.rpc_url,
        )
        self.assertEqual(preview["account_kind"], "generic")
        account = self.cli_json(
            "account-watch", "create", "--address", PROGRAM_ID, "--cluster", "custom",
            "--rpc-url", self.rpc_url, "--name", "e2e-account",
        )
        account_id = account["id"]
        self.assertEqual(account["poll_interval_seconds"], 60)
        self.assertEqual(account["alert_rule_count"], 0)
        self.assertEqual(
            self.cli_json("account-watch", "update", account_id, "--name", "renamed-account")["name"],
            "renamed-account",
        )
        self.assertFalse(self.cli_json("account-watch", "pause", account_id)["is_active"])
        self.assertTrue(self.cli_json("account-watch", "resume", account_id)["is_active"])
        self.assertEqual(self.cli_json("account-watch", "get", account_id)["address"], PROGRAM_ID)
        self.cli_json("account-watch", "list", "--active", "true", "--all")
        self.assertIn("events", self.cli_json("account-watch", "events", account_id, "--all"))
        account_rule = self.cli_json(
            "alert-rules", "create", "--name", "e2e-account-watch",
            "--event-types", "account.balance_changed,account.owner_changed",
            "--channels", '{"in_app":true}', "--filters", json.dumps({"monitored_account_ids": [account_id]}),
            "--detection-configs", json.dumps({
                account_id: [
                    {"type": "balance_change", "direction": "decrease", "min_lamports": "1"},
                    {"type": "owner_change"},
                ]
            }),
        )
        self.assertIn(account_id, account_rule["detection_configs"])
        account_rule = self.cli_json(
            "alert-rules", "update", account_rule["id"], "--detection-configs", json.dumps({
                account_id: [
                    {"type": "balance_change", "direction": "decrease", "min_lamports": "2"},
                    {"type": "owner_change"},
                ]
            }),
        )
        self.assertEqual(
            account_rule["detection_configs"][account_id][0]["min_lamports"], "2"
        )
        linked_account_rules = self.cli_json("account-watch", "alert-rules", account_id)
        self.assertEqual([rule["id"] for rule in linked_account_rules], [account_rule["id"]])
        self.cli("alert-rules", "delete", account_rule["id"], "--yes")
        self.cli("account-watch", "delete", account_id, "--yes")

        webhook = self.cli_json("webhooks", "create", "--url", "https://example.com/hooks", "--secret", "e2e-secret")
        self.cli_json("webhooks", "update", webhook["id"], "--active", "false")
        self.assertIn("deliveries", self.cli_json("webhooks", "deliveries", webhook["id"]))
        self.cli("webhooks", "delete", webhook["id"], "--yes")

        group = self.cli_json("alert-groups", "create", "--name", "e2e-group", "--emails", "security@example.com")
        self.cli_json("alert-groups", "update", group["id"], "--name", "e2e-renamed")
        self.cli("alert-groups", "delete", group["id"], "--yes")
        rule = self.cli_json(
            "alert-rules", "create", "--name", "e2e-rule", "--event-types", "scan.completed",
            "--channels", '{"in_app":true}', "--filters", '{"repository_urls":["https://github.com/acme/protocol"]}',
        )
        self.cli_json("alert-rules", "update", rule["id"], "--active", "false")
        self.cli("alert-rules", "delete", rule["id"], "--yes")

        self.assertIn("notifications", self.cli_json("notifications", "list"))
        self.assertIn("unread_count", self.cli_json("notifications", "unread-count"))
        self.cli("notifications", "read-all")
        self.assertIn("repos", self.cli_json("repos", "list"))
        self.assertIsInstance(self.cli_json("integrations", "list"), list)
        self.assertIn("packs", self.cli_json("billing", "credit-packs", self.org_id))
        self.assertEqual(self.cli_json("rpc", "validate", "--rpc-url", self.rpc_url)["status"], "valid")
        self.assertIn("id", self.cli_json("feedback", "submit", "--rating", "5", "--category", "general", "--message", "CLI e2e feedback"))

        self.cli("auth", "login", "--api-key-stdin", "--store", "file", input_text=self.api_key + "\n", key=None)
        stored = self.cli_json("auth", "status", "--verify", key=None)
        self.assertEqual(stored["source"], "credential file")


if __name__ == "__main__":
    unittest.main()
