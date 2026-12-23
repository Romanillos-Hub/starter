#!/usr/bin/env python3
"""Offline tests of script/bunny-apply.py: a fake HTTP layer stands in for bunny.

Run: python3 -I script/test_bunny_apply.py
"""

import importlib.util
import io
import contextlib
import os
import shutil
import subprocess
import tempfile
import sys
import tomllib
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("bunny_apply", HERE / "bunny-apply.py")
ba = importlib.util.module_from_spec(spec)
sys.modules["bunny_apply"] = ba
spec.loader.exec_module(ba)

DNS = {}  # host -> (final name, addresses); the tests never ask the real one
ba.resolve = lambda host: DNS.get(host, ("", set()))

CONFIG = """
[app]
region_env = "DEPLOY_BUNNY_REGION"
[database]
name_env = "DEPLOY_BUNNY_DATABASE"
region_env = "DEPLOY_BUNNY_REGION"
storage_region = "eu-west-1"
[[storage_zone]]
name_env = "S3_BUCKET"
region = "DE"
s3 = true
keys = ["S3_ACCESS_KEY_ID", "S3_SECRET_ACCESS_KEY"]
[hostnames]
from_env = ["APP_URL", "SITE_URL"]
forward_host_header = true
vary_cache_by_hostname = true
force_ssl = true
[[edge_rule]]
description = "API responses are private"
url = "*/api/*"
response_header = "Cache-Control"
value = "private, no-store"
"""

ADD_RULE = "/pullzone/7/edgerules/addOrUpdate"


def stored_rule(**changes):
    """The wanted rule as bunny gives it back."""
    return {
        "Guid": "g-1", "ActionType": 5, "ActionParameter1": "Cache-Control", "ActionParameter2": "private, no-store",
        "ActionParameter3": None, "ExtraActions": [], "TriggerMatchingType": 0, "Enabled": True, "OrderIndex": 1,
        "Triggers": [{"Type": 0, "PatternMatches": ["*/api/*"], "PatternMatchingType": 0, "Parameter1": None}],
        "Description": "written by hand", "ReadOnly": False, **changes,
    }

ENV = {
    "DEPLOY_SERVICE": "demo", "DEPLOY_BUNNY_DATABASE": "demo-prod", "DEPLOY_BUNNY_REGION": "ES", "DEPLOY_BUNNY_API_KEY": "k",
    "S3_BUCKET": "demo-files", "APP_URL": "https://app.demo.org", "SITE_URL": "https://demo.org/",
    "DATABASE_URL": "libsql://1-demo-prod.lite.bunnydb.net", "DATABASE_AUTH_TOKEN": "there",
    "S3_ACCESS_KEY_ID": "demo-files", "S3_SECRET_ACCESS_KEY": "there", "METRICS_TOKEN": "there", "AUTH_SIGNING_KEY_PEM": "there",
    "DEPLOY_URL": "https://demo-1.bunny.run",
}


class FakeBunny:
    """Just enough of bunny's API to be asked and changed; records every call."""

    def __init__(self, app=True, zones=(), databases=(), hostnames=("demo-1.bunny.run",), vary=False, rules=()):
        self.calls = []
        self.app = app
        self.zones = list(zones)
        self.zone_type = 1
        self.certifies = True
        self.databases = list(databases)
        self.pull = {"Id": 7, "Hostnames": [{"Value": h, "HasCertificate": True, "ForceSSL": True} for h in hostnames], "AddHostHeader": True, "EnableHostnameVary": vary,
                     "EdgeRules": list(rules)}

    def request(self, method, url, body=None):
        self.calls.append((method, url.replace("https://api.bunny.net", ""), body))
        path = url.replace("https://api.bunny.net", "")
        if method == "GET" and path.startswith("/mc/apps?"):
            return {"items": [{"id": "a1", "name": "demo-production"}] if self.app else []}
        if method == "GET" and path == "/mc/apps/a1":
            return {"containerTemplates": [{"endpoints": [{"type": "cdn", "publicHost": "app.demo.org", "pullZoneId": "7"}]}]}
        if method == "GET" and path.startswith("/storagezone"):
            return [{"Name": n, "Password": f"{n}-password", "StorageZoneType": self.zone_type} for n in self.zones]
        if method == "POST" and path == "/storagezone":
            self.zones.append(body["Name"])
            return {}
        if method == "GET" and path == "/database/v3/databases?page=1&perPage=1000":
            return {"Items": [{"Name": n, "Id": f"db_{n}", "Url": f"libsql://1-{n}.lite.bunnydb.net/"} for n in self.databases], "CurrentPage": 1, "HasMoreItems": False}
        if method == "POST" and path == "/database/v3/databases":
            assert set(body) == {"Name", "StorageRegion", "PrimaryRegions", "ReplicasRegions"}  # all required
            self.databases.append(body["Name"])
            return {}
        if method == "PUT" and path == "/database/v3/databases/db_demo-prod/auth/generate":
            assert body == {"Authorization": "full-access"}, body
            return {"Token": "new-token", "ExpiresAt": None}
        if method == "GET" and path == "/pullzone/7":
            return self.pull
        if method == "POST" and path == "/pullzone/7/addHostname":
            self.pull["Hostnames"].append({"Value": body["Hostname"], "HasCertificate": False, "ForceSSL": False})
            return None
        if method == "GET" and path.startswith("/pullzone/loadFreeCertificate?hostname="):
            self.host(path.split("=")[1])["HasCertificate"] = self.certifies
            return None
        if method == "POST" and path == "/pullzone/7/setForceSSL":
            self.host(body["Hostname"])["ForceSSL"] = body["ForceSSL"]
            return None
        if method == "POST" and path == "/pullzone/7/purgeCache":
            return None
        if method == "POST" and path == ADD_RULE:
            assert "Guid" not in body, "a Guid would change a rule that is there"
            self.pull["EdgeRules"].append({"Guid": f"g-{len(self.pull['EdgeRules']) + 1}", **body})
            return None
        if method == "POST" and path == "/pullzone/7":
            self.pull.update(body)
            return None
        raise AssertionError(f"unexpected call {method} {path}")

    def host(self, name):
        return next(h for h in self.pull["Hostnames"] if h["Value"] == name)

    def certificates_asked(self):
        return [c[1].split("=")[1] for c in self.calls if "loadFreeCertificate" in c[1]]

    def writes(self):
        return [c for c in self.calls if c[0] != "GET"]


def plan(fake):
    return ba.plan_infra(fake, tomllib.loads(CONFIG), ENV, "production")


class PlanTests(unittest.TestCase):
    def test_empty_account_wants_everything_that_can_be_created(self):
        p = plan(FakeBunny())
        what = [a.what for a in p.pending]
        self.assertIn("storage zone demo-files", what)
        self.assertIn("database demo-prod", what)
        self.assertIn("hostname app.demo.org", what)
        self.assertIn("hostname demo.org", what)  # path and slash stripped
        self.assertIn("pull zone 7 settings", what)  # vary cache is off: drift
        self.assertEqual(plan(FakeBunny()).pending[0].kind, "create")

    def test_plan_never_writes(self):
        f = FakeBunny()
        plan(f)
        self.assertEqual(f.writes(), [])

    def test_missing_app_is_a_note_not_a_creation(self):
        p = plan(FakeBunny(app=False))
        self.assertTrue(any("just ship" in a.detail for a in p.actions))
        self.assertFalse([a for a in p.pending if "hostname" in a.what])

    def test_dns_hint_names_the_b_cdn_address(self):
        p = plan(FakeBunny(hostnames=["demo-1.b-cdn.net", "demo-1.bunny.run"]))
        self.assertTrue(any("CNAME demo.org -> demo-1.b-cdn.net" in a.detail for a in p.pending))

    def test_apply_is_idempotent(self):
        f = FakeBunny()
        ba.apply_plan(plan(f), fix_drift=True, out=lambda *_: None)
        self.assertEqual(plan(f).pending, [])
        before = len(f.writes())
        ba.apply_plan(plan(f), fix_drift=True, out=lambda *_: None)
        self.assertEqual(len(f.writes()), before)

    def test_apply_creates_only_what_is_missing(self):
        f = FakeBunny(zones=["demo-files"], databases=["demo-prod"], hostnames=["demo-1.bunny.run", "demo.org"], vary=True,
                      rules=[stored_rule()])
        ba.apply_plan(plan(f), fix_drift=True, out=lambda *_: None)
        self.assertEqual(f.writes(), [("POST", "/pullzone/7/addHostname", {"Hostname": "app.demo.org"})])

    def test_drift_needs_the_flag(self):
        f = FakeBunny(zones=["demo-files"], databases=["demo-prod"], hostnames=["demo-1.bunny.run", "demo.org", "app.demo.org"],
                      rules=[stored_rule()])
        ba.apply_plan(plan(f), fix_drift=False, out=lambda *_: None)
        self.assertEqual(f.writes(), [])
        ba.apply_plan(plan(f), fix_drift=True, out=lambda *_: None)
        self.assertEqual(f.writes(), [("POST", "/pullzone/7", {"EnableHostnameVary": True}), ("POST", "/pullzone/7/purgeCache", {})])

    def in_place(self, *rules):
        """An account that lacks at most the edge rule."""
        return FakeBunny(zones=["demo-files"], databases=["demo-prod"], vary=True, rules=rules,
                         hostnames=["demo-1.bunny.run", "demo.org", "app.demo.org"])

    def test_a_missing_edge_rule_is_added_once_and_the_others_stay(self):
        others = [
            stored_rule(Guid="g-7", ActionType=4),
            stored_rule(Guid="g-8", ActionParameter1="X-Robots-Tag"),
            stored_rule(Guid="g-9", Triggers=[{"Type": 0, "PatternMatches": ["*/assets/*"], "PatternMatchingType": 0}]),
            stored_rule(Guid="g-10", TriggerMatchingType=2),
        ]
        f = self.in_place(*others)
        p = plan(f)
        self.assertEqual([(a.kind, a.what) for a in p.pending], [("create", "edge rule Cache-Control on */api/*")])
        self.assertIn("+ edge rule Cache-Control on */api/*: set to 'private, no-store'", ba.render(p))
        self.assertEqual(f.writes(), [])
        for _ in range(2):
            ba.apply_plan(plan(f), fix_drift=False, out=lambda *_: None)
        self.assertEqual(f.writes(), [("POST", ADD_RULE, {
            "ActionType": 5, "ActionParameter1": "Cache-Control", "ActionParameter2": "private, no-store",
            "Triggers": [{"Type": 0, "PatternMatches": ["*/api/*"], "PatternMatchingType": 0}],
            "TriggerMatchingType": 0, "Enabled": True, "Description": "API responses are private"})])
        self.assertEqual(f.pull["EdgeRules"][:4], others)
        self.assertEqual(plan(f).pending, [])

    def test_a_rule_made_by_hand_is_recognised(self):
        for rule in (stored_rule(), stored_rule(ActionParameter1="cache-control", Description=None)):
            self.assertEqual(plan(self.in_place(rule)).pending, [])

    def test_a_rule_that_says_something_else_is_shown_and_never_written(self):
        for rule in (stored_rule(ActionParameter2="no-cache"), stored_rule(Enabled=False)):
            f = self.in_place(rule)
            self.assertEqual([a.kind for a in plan(f).pending], ["drift"])
            self.assertIn("dashboard", ba.render(plan(f)))
            ba.apply_plan(plan(f), fix_drift=True, out=lambda *_: None)
            self.assertEqual(f.writes(), [])

    def test_a_zone_without_its_rules_is_not_read_as_a_zone_with_none(self):
        f = self.in_place()
        f.pull["EdgeRules"] = None
        self.assertEqual([a.kind for a in plan(f).pending], ["create"])
        del f.pull["EdgeRules"]
        with self.assertRaisesRegex(ba.ApiError, "edge rules"):
            plan(f)

    def test_edge_rules_need_the_app(self):
        p = plan(FakeBunny(app=False))
        self.assertTrue(any(a.what == "edge rules" and "just ship" in a.detail for a in p.actions))

    def test_the_projects_own_file_is_valid(self):
        cfg = tomllib.loads((HERE.parent / "deploy" / "bunny.toml").read_text())
        rule = ba.edge_rule(cfg["edge_rule"][0])
        self.assertEqual(rule["Triggers"][0]["PatternMatches"], ["*/api/*"])
        self.assertEqual((rule["ActionType"], rule["ActionParameter1"], rule["ActionParameter2"]),
                         (5, "Cache-Control", "private, no-store"))
        with self.assertRaisesRegex(ValueError, "response_header"):
            ba.edge_rule({"url": "*/api/*", "value": "x"})

    def test_a_variable_may_hold_several_hostnames(self):
        cfg = {"hostnames": {"from_env": ["DEPLOY_HOSTNAMES", "APP_URL"]}}
        def wanted(**env):
            p = ba.plan_infra(FakeBunny(), cfg, {**ENV, "SITE_URL": "", "APP_URL": "", "AUTH_ISSUER": "https://x.org", **env}, "production")
            return [a.what for a in p.pending if "hostname" in a.what]
        self.assertEqual(wanted(DEPLOY_HOSTNAMES="api.demo.org, admin.demo.org", APP_URL="https://api.demo.org"),
                         ["hostname api.demo.org", "hostname admin.demo.org"])
        self.assertEqual(wanted(DEPLOY_HOSTNAMES=""), [])

    def test_s3_zone_is_created_with_s3_on(self):
        f = FakeBunny()
        ba.apply_plan(plan(f), fix_drift=False, out=lambda *_: None)
        zone = [c for c in f.writes() if c[1] == "/storagezone"][0][2]
        self.assertEqual((zone["Name"], zone["Region"], zone["StorageZoneType"]), ("demo-files", "DE", 1))

    def test_unknown_or_partial_lists_stop_instead_of_reading_as_empty(self):
        for payload in (None, {}, {"databases": [{"name": "demo-prod"}]}, {"Items": [], "HasMoreItems": True}):
            with self.assertRaises(ba.ApiError):
                ba.items(payload)
        self.assertEqual(ba.items({"Items": []}), [])

    def test_database_name_over_bunnys_limit_is_refused(self):
        with self.assertRaisesRegex(ValueError, "16 characters"):
            ba.plan_infra(FakeBunny(), tomllib.loads(CONFIG), {**ENV, "DEPLOY_BUNNY_DATABASE": "a" * 17}, "production")

    def test_missing_env_variable_names_it(self):
        with self.assertRaisesRegex(ValueError, "S3_BUCKET"):
            ba.plan_infra(FakeBunny(), tomllib.loads(CONFIG), {**ENV, "S3_BUCKET": ""}, "production")


class CredentialsTests(unittest.TestCase):
    ONLY_DB = {"database": tomllib.loads(CONFIG)["database"]}
    TOKEN_CALL = ("PUT", "/database/v3/databases/db_demo-prod/auth/generate", {"Authorization": "full-access"})

    def apply(self, fake, saved, **env):
        p = ba.plan_infra(fake, self.ONLY_DB, {**ENV, **env}, "production", saved.__setitem__)
        ba.apply_plan(p, fix_drift=False, out=lambda *_: None)
        return p

    def test_a_new_database_gets_its_credentials_in_the_same_run(self):
        f, saved = FakeBunny(), {}
        self.apply(f, saved, DATABASE_URL="", DATABASE_AUTH_TOKEN="")
        self.assertEqual(saved, {"DATABASE_URL": "libsql://1-demo-prod.lite.bunnydb.net", "DATABASE_AUTH_TOKEN": "new-token"})
        again = {}
        self.assertEqual(self.apply(f, again, **saved).pending, [])
        self.assertEqual(again, {})
        self.assertEqual(f.writes().count(self.TOKEN_CALL), 1)

    def test_only_what_is_empty_is_filled(self):
        f, saved = FakeBunny(databases=["demo-prod"]), {}
        self.apply(f, saved, DATABASE_URL="")
        self.assertEqual((list(saved), f.writes()), (["DATABASE_URL"], []))
        saved.clear()
        self.apply(f, saved, DATABASE_AUTH_TOKEN="")
        self.assertEqual(saved, {"DATABASE_AUTH_TOKEN": "new-token"})

    def test_no_token_for_an_address_of_another_database(self):
        f = FakeBunny(databases=["demo-prod"])
        with self.assertRaisesRegex(ba.ApiError, "not the address"):
            self.apply(f, {}, DATABASE_URL="libsql://other.lite.bunnydb.net", DATABASE_AUTH_TOKEN="")
        self.assertEqual(f.writes(), [])

    def test_no_token_when_there_is_nowhere_to_save_it(self):
        def refuse(*_):
            raise ba.ApiError("sops could not save")
        for save in (ba.nowhere, refuse):
            f = FakeBunny(databases=["demo-prod"])
            p = ba.plan_infra(f, self.ONLY_DB, {**ENV, "DATABASE_URL": "", "DATABASE_AUTH_TOKEN": ""}, "production", save)
            self.assertEqual(len(p.pending), 1)
            with self.assertRaises(ba.ApiError):
                ba.apply_plan(p, fix_drift=False, out=lambda *_: None)
            self.assertEqual(f.writes(), [])

    def test_the_token_is_never_printed(self):
        f, saved, out = FakeBunny(), {}, []
        p = ba.plan_infra(f, self.ONLY_DB, {**ENV, "DATABASE_URL": "", "DATABASE_AUTH_TOKEN": ""}, "production", saved.__setitem__)
        out.append(ba.render(p))
        ba.apply_plan(p, fix_drift=False, out=out.append)
        self.assertNotIn("new-token", "\n".join(out))

    @unittest.skipUnless(shutil.which("sops") and shutil.which("age-keygen"), "sops or age is not installed")
    def test_a_secret_is_saved_encrypted_and_the_others_stay(self):
        d = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, d)
        subprocess.run(["age-keygen", "-o", str(d / "key")], check=True, capture_output=True)
        public = subprocess.run(["age-keygen", "-y", str(d / "key")], check=True, capture_output=True, text=True).stdout.strip()
        f = d / "production.secrets.env"
        f.write_text("KEPT=as it was\nDATABASE_AUTH_TOKEN=\n")
        before = dict(os.environ)
        self.addCleanup(lambda: (os.environ.clear(), os.environ.update(before)))
        os.environ["SOPS_AGE_KEY_FILE"] = str(d / "key")
        subprocess.run(["sops", "encrypt", "--age", public, "--in-place", str(f)], check=True, capture_output=True,
                       cwd=d)  # away from the project's own .sops.yaml
        ba.save_secret(f, "DATABASE_AUTH_TOKEN", "ey.a=b-_c")
        ba.save_secret(f, "DATABASE_URL", "libsql://x")  # a line that was not there
        self.assertNotIn("ey.a=b-_c", f.read_text())
        r = subprocess.run(["sops", "decrypt", str(f)], check=True, capture_output=True, text=True)
        self.assertEqual(ba.parse_env(r.stdout),
                         {"KEPT": "as it was", "DATABASE_AUTH_TOKEN": "ey.a=b-_c", "DATABASE_URL": "libsql://x"})
        with self.assertRaises(ba.ApiError) as cm:
            ba.save_secret(d / "missing.env", "K", "hidden")
        self.assertNotIn("hidden", str(cm.exception))


class FillTests(unittest.TestCase):
    """What the project's files get: storage keys, own secrets, the address."""

    def apply(self, fake, **env):
        saved, recorded = {}, {}
        p = ba.plan_infra(fake, tomllib.loads(CONFIG), {**ENV, **env}, "production", saved.__setitem__, recorded.__setitem__)
        ba.apply_plan(p, fix_drift=False, out=lambda *_: None)
        return p, saved, recorded

    def test_a_new_zone_gives_its_keys_in_the_same_run(self):
        p, saved, _ = self.apply(FakeBunny(), S3_ACCESS_KEY_ID="", S3_SECRET_ACCESS_KEY="")
        self.assertEqual(saved, {"S3_ACCESS_KEY_ID": "demo-files", "S3_SECRET_ACCESS_KEY": "demo-files-password"})
        self.assertNotIn("demo-files-password", ba.render(p))

    def test_keys_of_another_zone_are_never_mixed(self):
        with self.assertRaisesRegex(ValueError, "S3_ACCESS_KEY_ID"):
            self.apply(FakeBunny(), S3_ACCESS_KEY_ID="other", S3_SECRET_ACCESS_KEY="")

    def test_a_zone_without_s3_gives_no_keys(self):
        f = FakeBunny(zones=["demo-files"])
        f.zone_type = 0
        with self.assertRaisesRegex(ba.ApiError, "S3"):
            self.apply(f, S3_SECRET_ACCESS_KEY="")

    @unittest.skipUnless(shutil.which("openssl"), "openssl is not installed")
    def test_the_projects_own_secrets_are_made_once(self):
        _, saved, _ = self.apply(FakeBunny(), METRICS_TOKEN="", AUTH_SIGNING_KEY_PEM="")
        self.assertRegex(saved["METRICS_TOKEN"], r"^[0-9a-f]{64}$")
        self.assertRegex(saved["AUTH_SIGNING_KEY_PEM"], r"^-----BEGIN PRIVATE KEY-----\\n[A-Za-z0-9+/=]+\\n-----END PRIVATE KEY-----\\n$")
        self.assertEqual(self.apply(FakeBunny(), **saved)[1], {})
        self.assertEqual(self.apply(FakeBunny(), METRICS_TOKEN="", METRICS_ENABLED="false")[1], {})

    def test_the_address_is_recorded_when_the_app_exists(self):
        self.assertEqual(self.apply(FakeBunny(app=False), DEPLOY_URL="")[2], {})
        self.assertEqual(self.apply(FakeBunny(), DEPLOY_URL="")[2], {"DEPLOY_URL": "https://app.demo.org"})
        self.assertEqual(self.apply(FakeBunny(), DEPLOY_URL="", APP_URL="")[2],
                         {"DEPLOY_URL": "https://app.demo.org", "AUTH_ISSUER": "https://app.demo.org"})
        self.assertEqual(self.apply(FakeBunny(), APP_URL="", AUTH_ISSUER="https://x.org")[2], {})

    def test_a_setting_goes_on_its_empty_line_only(self):
        d = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, d)
        f = d / "production.env"
        f.write_text("# DEPLOY_URL= is empty at first\nDEPLOY_URL=\nB=1\n")
        ba.save_setting(f, "DEPLOY_URL", "https://x.org")
        self.assertEqual(f.read_text(), "# DEPLOY_URL= is empty at first\nDEPLOY_URL=https://x.org\nB=1\n")
        for key in ("DEPLOY_URL", "B", "C"):  # filled, filled, not there
            with self.assertRaises(ba.ApiError):
                ba.save_setting(f, key, "https://y.org")


class CertificateTests(unittest.TestCase):
    def setUp(self):
        DNS.clear()
        self.addCleanup(DNS.clear)
        self.fake = FakeBunny(zones=["demo-files"], databases=["demo-prod"], hostnames=["demo-1.b-cdn.net"], vary=True, rules=[stored_rule()])

    def apply(self, fix_drift=False, **hostnames):
        cfg = tomllib.loads(CONFIG)
        cfg["hostnames"].update(hostnames)
        p = ba.plan_infra(self.fake, cfg, ENV, "production")
        ba.apply_plan(p, fix_drift, out=lambda *_: None)
        return p

    def test_no_certificate_is_asked_before_the_dns_points_here(self):
        DNS["app.demo.org"] = ("old.example.net", {"192.0.2.9"})
        self.apply()
        p = self.apply()
        self.assertEqual((self.fake.certificates_asked(), p.pending), ([], []))
        self.assertIn("CNAME app.demo.org -> demo-1.b-cdn.net", ba.render(p))

    def test_a_hostname_gets_its_certificate_and_https_once_dns_is_ready(self):
        DNS["app.demo.org"] = ("demo-1.b-cdn.net", {"192.0.2.1"})
        DNS["demo-1.b-cdn.net"] = ("demo-1.b-cdn.net", {"192.0.2.1", "192.0.2.2"})
        self.apply()
        self.assertEqual(self.fake.certificates_asked(), ["app.demo.org"])
        self.assertTrue(self.fake.host("app.demo.org")["ForceSSL"])
        DNS["demo.org"] = ("demo.org", {"192.0.2.2"})  # an apex: no CNAME, the same address
        self.assertEqual([a.what for a in self.apply().pending], ["certificate of demo.org"])
        self.assertEqual(self.apply().pending, [])
        self.assertEqual(self.fake.certificates_asked(), ["app.demo.org", "demo.org"])

    def test_https_is_forced_only_where_asked(self):
        for h in ("app.demo.org", "demo.org"):
            DNS[h] = ("demo-1.b-cdn.net", set())
        self.apply(force_ssl=["app.demo.org"])
        self.assertEqual([self.fake.host(h)["ForceSSL"] for h in ("app.demo.org", "demo.org")], [True, False])
        self.assertEqual(self.apply(force_ssl=["app.demo.org"]).pending, [])
        self.assertEqual([a.kind for a in self.apply().pending], ["drift"])  # on one that is live: only with the flag
        self.assertFalse(self.fake.host("demo.org")["ForceSSL"])
        self.apply(fix_drift=True)
        self.assertTrue(self.fake.host("demo.org")["ForceSSL"])

    def test_an_answer_without_a_certificate_is_an_error(self):
        DNS["app.demo.org"] = ("demo-1.b-cdn.net", set())
        self.fake.certifies = False
        with self.assertRaisesRegex(ba.ApiError, "no certificate yet"):
            self.apply()
        self.assertFalse(self.fake.host("app.demo.org")["ForceSSL"])


class CliTests(unittest.TestCase):
    def project(self, **env):
        d = Path(tempfile.mkdtemp())
        (d / "deploy").mkdir()
        (d / "deploy" / "bunny.toml").write_text(CONFIG)
        plain = "\n".join(f"{k}={v}" for k, v in {**ENV, **env}.items() if k != "DEPLOY_BUNNY_API_KEY")
        (d / "deploy" / "production.env").write_text(plain)
        (d / "secrets").write_text("DEPLOY_BUNNY_API_KEY=k\n")
        return d

    def run_cli(self, *args, fake):
        d = self.project()
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = ba.main([*args, "--root", str(d), "--env-file", str(d / "secrets")], http_factory=lambda key: fake)
        return code, out.getvalue()

    def test_plan_exits_2_when_changes_are_pending_and_writes_nothing(self):
        f = FakeBunny()
        code, out = self.run_cli("--plan", fake=f)
        self.assertEqual(code, 2)
        self.assertIn("+ storage zone demo-files", out)
        self.assertEqual(f.writes(), [])

    def test_apply_then_plan_is_clean(self):
        f = FakeBunny()
        self.run_cli("--apply", "--fix-drift", fake=f)
        code, out = self.run_cli("--plan", fake=f)
        self.assertEqual(code, 0)
        self.assertIn("matches", out)


class DeployFilesTests(unittest.TestCase):
    @unittest.skipUnless(shutil.which("just"), "just is not installed")
    def test_the_recipe_passes_its_arguments_on(self):
        for given, expected in (([], "--env production"), (["staging", "--fix-drift"], "--env staging --fix-drift")):
            r = subprocess.run(["just", "--dry-run", "infra-apply", *given], cwd=HERE.parent, capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertTrue(r.stderr.strip().endswith(f"--apply {expected}"), r.stderr)

    def test_the_list_of_secrets_names_both_halves_of_the_first_admin(self):
        text = (HERE.parent / "deploy" / "production.env").read_text()
        secrets = text.split("# In deploy/production.secrets.env (encrypted):")[1]
        for name in ("BOOTSTRAP_ADMIN_EMAIL", "BOOTSTRAP_ADMIN_PASSWORD"):
            self.assertIn(name, secrets)


class EnvAndErrorTests(unittest.TestCase):
    def test_parse_env_strips_one_matching_pair_of_quotes(self):
        env = ba.parse_env("A=\"x y\"\nB='z'\nC=\"half\nD=\"\"q\"\"\nE=plain\nF=\"'mixed'\"\n")
        self.assertEqual(env["A"], "x y")
        self.assertEqual(env["B"], "z")
        self.assertEqual(env["C"], '"half')
        self.assertEqual(env["D"], '"q"')
        self.assertEqual(env["E"], "plain")
        self.assertEqual(env["F"], "'mixed'")

    def test_bad_resource_names_are_refused_before_any_write(self):
        for bad in ["a b", "a/b", "a;b", "../x", "a\n", ""]:
            f = FakeBunny()
            with self.assertRaises(ValueError):
                ba.plan_infra(f, tomllib.loads(CONFIG), {**ENV, "S3_BUCKET": bad or " "}, "production")
            self.assertEqual(f.writes(), [])
        with self.assertRaises(ValueError):
            ba.plan_infra(FakeBunny(), tomllib.loads(CONFIG), {**ENV, "DEPLOY_SERVICE": "x y"}, "production")

    def test_http_errors_show_only_status_and_bunnys_message(self):
        import urllib.error
        body = b'{"Message": "Name taken", "Echo": "secret-key-123"}'
        err = urllib.error.HTTPError("u", 400, "Bad", {}, io.BytesIO(body))
        orig = ba.urllib.request.urlopen
        ba.urllib.request.urlopen = lambda *a, **k: (_ for _ in ()).throw(err)
        try:
            with self.assertRaises(ba.ApiError) as cm:
                ba.Http("k").request("POST", "https://api.bunny.net/x", {})
        finally:
            ba.urllib.request.urlopen = orig
        msg = str(cm.exception)
        self.assertIn("answered 400: Name taken", msg)
        self.assertNotIn("secret-key-123", msg)

    def test_non_json_error_body_is_dropped(self):
        self.assertEqual(ba.error_message(b"<html>key=abc</html>"), "")


if __name__ == "__main__":
    unittest.main()
