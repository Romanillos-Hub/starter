#!/usr/bin/env python3
"""Make the bunny.net account match deploy/bunny.toml.

    script/bunny-apply.py --plan  [--env production]   show the differences
    script/bunny-apply.py --apply [--env production]   create what is missing

Idempotent: a second --apply finds nothing to do. It only creates. Settings
that differ on an existing pull zone are reported, and changed only with
--fix-drift. An edge rule that is there is never changed. The Magic Containers
app is created by `just ship`, so here it is only looked up (hostnames need it).

--apply also fills in what is empty, and never replaces a value that is there:
  deploy/<env>.secrets.env  the database's address and token, the storage zones'
                            keys, METRICS_TOKEN and AUTH_SIGNING_KEY_PEM (made
                            here). Encrypted, never printed.
  deploy/<env>.env          DEPLOY_URL (and AUTH_ISSUER) once the app exists.
Custom hostnames get their free certificate when their DNS points at bunny; until
then the plan says which record is missing.

Names and regions come from deploy/<env>.env, the API key from
deploy/<env>.secrets.env (sops) or from --env-file. Exit: 0 in sync (or applied),
2 when --plan found differences, 1 on an error.

The Magic Containers calls are the ones deploy/targets/bunny.sh uses. An
answer whose shape is not the expected one is an error, never "nothing exists":
otherwise --apply would create duplicates.
Standard library only.
"""

from __future__ import annotations

import argparse
import json
import re
import secrets as random_secrets
import socket
import subprocess
import sys
import tomllib
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable

MC = "https://api.bunny.net/mc"
CORE = "https://api.bunny.net"
DB = "https://api.bunny.net/database/v3"


class ApiError(Exception):
    pass


class Http:
    """The only place that touches the network; tests replace it."""

    def __init__(self, key: str):
        self.key = key

    def request(self, method: str, url: str, body: Any = None) -> Any:
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(url, data=data, method=method)
        req.add_header("AccessKey", self.key)
        req.add_header("Accept", "application/json")
        if data is not None:
            req.add_header("Content-Type", "application/json")
        try:
            with urllib.request.urlopen(req, timeout=30) as res:
                raw = res.read()
        except urllib.error.HTTPError as e:
            raise ApiError(f"{method} {url} answered {e.code}{error_message(e.read())}") from e
        except urllib.error.URLError as e:
            raise ApiError(f"{method} {url} failed: {e.reason}") from e
        return json.loads(raw) if raw.strip() else None


def error_message(raw: bytes) -> str:
    """`: <message>` from bunny's error body, or nothing. Never the raw body:
    it may echo what was sent."""
    try:
        body = json.loads(raw)
    except ValueError:
        return ""
    if isinstance(body, dict):
        for key in ("Message", "message", "error", "Error"):
            if isinstance(body.get(key), str):
                return f": {body[key][:200]}"
    return ""


def items(payload: Any) -> list[dict]:
    """Bunny lists come as a bare array or as {"items": [...]} / {"Items": [...]}.
    Anything else, or a list with more pages, is refused."""
    if isinstance(payload, list):
        return payload
    if isinstance(payload, dict):
        if payload.get("HasMoreItems") or payload.get("hasMoreItems"):
            raise ApiError("a bunny list has more than one page: not everything was read")
        for key in ("items", "Items"):
            if isinstance(payload.get(key), list):
                return payload[key]
    raise ApiError("bunny answered a list in a shape this script does not know")


@dataclass
class Action:
    kind: str  # create | drift | note
    what: str
    detail: str = ""
    run: Callable[[], Any] | None = None
    changes: bool = True


@dataclass
class Plan:
    actions: list[Action] = field(default_factory=list)

    def add(self, *a, **kw) -> None:
        self.actions.append(Action(*a, **kw))

    @property
    def pending(self) -> list[Action]:
        return [a for a in self.actions if a.changes and a.kind in ("create", "drift")]


def parse_env(text: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in text.splitlines():
        line = line.strip()
        if line and not line.startswith("#") and "=" in line:
            k, v = line.split("=", 1)
            out[k.strip()] = unquote(v.strip())
    return out


def unquote(v: str) -> str:
    """Strip ONE matching pair of surrounding quotes, as dotenv files have."""
    if len(v) >= 2 and v[0] == v[-1] and v[0] in "\"'":
        return v[1:-1]
    return v


NAME = re.compile(r"[A-Za-z0-9-]+")
DB_NAME_MAX = 16  # bunny's limit


def checked_name(what: str, name: str | None) -> str:
    """A resource name is only letters, digits and dashes; anything else is
    refused before it reaches bunny."""
    if not name or not NAME.fullmatch(name):
        raise ValueError(f"{what} name {name!r} must match [A-Za-z0-9-]+")
    return name


def value(cfg: dict, env: dict[str, str], key: str, default: str | None = None) -> str | None:
    """cfg[key] or the env variable named by cfg[key + '_env']."""
    if key in cfg:
        return str(cfg[key])
    var = cfg.get(key + "_env")
    if var:
        v = env.get(var, "")
        if not v:
            raise ValueError(f"{var} is empty or missing in the env files (bunny.toml needs it for '{key}')")
        return v
    return default


def host_of(url: str) -> str:
    return urllib.parse.urlparse(url if "//" in url else "//" + url).hostname or ""


S3_ZONE = 1  # StorageZoneType; it can only be chosen when the zone is created
SET_RESPONSE_HEADER = 5  # EdgeRuleActionType; 4 is "Block Request"
MATCH_URL = 0  # TriggerTypes
MATCH_ANY = 0  # PatternMatchingTypes and TriggerMatchingTypes


def edge_rule(cfg: dict) -> dict:
    """One [[edge_rule]] of bunny.toml as bunny's EdgeRuleV2Model. Without a
    Guid, so bunny makes a new rule; without an OrderIndex, so it runs last."""
    url, header, value_ = (cfg.get(k) for k in ("url", "response_header", "value"))
    if not (url and header and value_):
        raise ValueError("an [[edge_rule]] of bunny.toml needs 'url', 'response_header' and 'value'")
    return {
        "ActionType": SET_RESPONSE_HEADER, "ActionParameter1": header, "ActionParameter2": value_,
        "Triggers": [{"Type": MATCH_URL, "PatternMatches": [url], "PatternMatchingType": MATCH_ANY}],
        "TriggerMatchingType": MATCH_ANY, "Enabled": True, "Description": cfg.get("description", ""),
    }


def same_place(rule: dict, wanted: dict) -> bool:
    """Whether a rule of the pull zone sets the wanted header on exactly the
    wanted addresses, whatever its value and description are."""
    triggers = rule.get("Triggers") or []
    return (
        rule.get("ActionType") == SET_RESPONSE_HEADER
        and (rule.get("ActionParameter1") or "").strip().lower() == wanted["ActionParameter1"].lower()
        and len(triggers) == 1
        and triggers[0].get("Type") == MATCH_URL
        and triggers[0].get("PatternMatches") == wanted["Triggers"][0]["PatternMatches"]
        # "Match None" is the opposite; with one pattern, any and all are the same.
        and triggers[0].get("PatternMatchingType") != 2
        and rule.get("TriggerMatchingType") != 2
    )


def plan_edge_rules(plan: Plan, http: Any, rules: list[dict], zone: dict) -> None:
    """Adds the rules that are missing. A rule that is there is somebody's
    decision: one that says something else is shown, and never written."""
    if rules and "EdgeRules" not in zone:
        raise ApiError("the pull zone came without its edge rules: not adding any")
    existing = zone.get("EdgeRules") or []  # bunny documents null as possible: no rules
    for rule in rules:
        body = edge_rule(rule)
        header, wanted = body["ActionParameter1"], body["ActionParameter2"]
        what = f"edge rule {header} on {rule['url']}"
        there = [r for r in existing if same_place(r, body)]
        if not there:
            plan.add("create", what, f"set to '{wanted}' on pull zone {zone['Id']}",
                     lambda body=body: http.request("POST", f"{CORE}/pullzone/{zone['Id']}/edgerules/addOrUpdate", body))
        elif all(r.get("Enabled") and r.get("ActionParameter2") == wanted for r in there):
            plan.add("note", what, "exists", changes=False)
        else:
            says = "; ".join(f"'{r.get('ActionParameter2')}'" + ("" if r.get("Enabled") else " (disabled)") for r in there)
            plan.add("drift", what, f"is {says}, not '{wanted}': change it in bunny's dashboard, this script does not")


CREDENTIALS = ("DATABASE_URL", "DATABASE_AUTH_TOKEN")
Save = Callable[[str, str], None]


def nowhere(key: str, _: str) -> None:
    raise ApiError(f"{key} is saved in the project's files: run without --env-file")


def signing_key() -> str:
    """An Ed25519 key in PEM, on one line with \\n escapes as dotenv needs it."""
    r = subprocess.run(["openssl", "genpkey", "-algorithm", "ed25519"], capture_output=True, text=True)
    if r.returncode or "PRIVATE KEY" not in r.stdout:
        raise ApiError("openssl could not make the signing key")
    return r.stdout.replace("\n", "\\n")


def plan_own_secrets(plan: Plan, env: dict[str, str], save: Save) -> None:
    """The secrets nobody has to think up: random, one per project."""
    makers = {"METRICS_TOKEN": lambda: random_secrets.token_hex(32), "AUTH_SIGNING_KEY_PEM": signing_key}
    if env.get("METRICS_ENABLED") == "false":
        del makers["METRICS_TOKEN"]
    for key, make in makers.items():
        if not env.get(key):
            plan.add("create", f"secret {key}", "made here, into the secrets file",
                     lambda key=key, make=make: save(key, make()))


def plan_storage_keys(plan: Plan, http: Any, env: dict[str, str], name: str, keys: list[str], save: Save) -> None:
    """The S3 keys of a storage zone: its name and its password."""
    if len(keys) != 2:
        raise ValueError("'keys' of a [[storage_zone]] names two variables: the access key id and the secret")
    id_var, secret_var = keys
    if env.get(id_var) and env.get(secret_var):
        return
    if env.get(id_var) and env[id_var] != name:
        raise ValueError(f"{id_var} is not storage zone {name}, and {secret_var} is empty: empty both, or fill both")

    def run() -> None:
        zone = next((z for z in items(http.request("GET", f"{CORE}/storagezone?page=1&perPage=1000")) if z.get("Name") == name), None)
        if zone is None or not zone.get("Password"):
            raise ApiError(f"bunny does not list storage zone {name} with its password yet: run it again in a minute")
        if zone.get("StorageZoneType") != S3_ZONE:
            raise ApiError(f"storage zone {name} has no S3 compatibility, and bunny only gives it to new zones")
        for key, secret in ((id_var, name), (secret_var, zone["Password"])):
            if not env.get(key):
                save(key, secret)

    plan.add("create", f"keys of storage zone {name}", f"{id_var} and {secret_var}, into the secrets file", run)


def resolve(host: str) -> tuple[str, set[str]]:
    """The name a host ends up at (its CNAME) and its addresses; empty if unknown."""
    try:
        found = socket.getaddrinfo(host, 443, type=socket.SOCK_STREAM, flags=socket.AI_CANONNAME)
    except OSError:
        return "", set()
    return (found[0][3] or "").rstrip(".").lower(), {f[4][0] for f in found}


def reaches_bunny(host: str, public: str) -> bool:
    """Whether bunny answers for the host, so that it can get a certificate: a
    CNAME to bunny, or (an apex cannot have one) an address of the endpoint."""
    name, addresses = resolve(host)
    return name.endswith((".b-cdn.net", ".bunny.run")) or bool(addresses & resolve(public)[1])


def plan_hostname(plan: Plan, http: Any, zone: dict, public: str, h: str, force: bool) -> None:
    """One custom domain: on the pull zone, with a certificate, HTTPS only if asked."""
    zid = zone["Id"]
    there = next((x for x in zone.get("Hostnames") or [] if x.get("Value") == h), None)
    ready = reaches_bunny(h, public)

    def force_ssl() -> None:
        http.request("POST", f"{CORE}/pullzone/{zid}/setForceSSL", {"Hostname": h, "ForceSSL": True})

    def certificate() -> None:
        http.request("GET", f"{CORE}/pullzone/loadFreeCertificate?hostname={urllib.parse.quote(h)}")
        # bunny can answer 200 before the certificate is there, or without one.
        now = http.request("GET", f"{CORE}/pullzone/{zid}")
        if not any(x.get("Value") == h and x.get("HasCertificate") for x in now.get("Hostnames") or []):
            raise ApiError(f"{h} has no certificate yet: run it again in a minute")
        if force:
            force_ssl()

    def add() -> None:
        http.request("POST", f"{CORE}/pullzone/{zid}/addHostname", {"Hostname": h})
        if ready:
            certificate()

    point = f"point its DNS at bunny (CNAME {h} -> {public}, no proxy) and apply again for its certificate"
    if there is None:
        plan.add("create", f"hostname {h}", f"on pull zone {zid}; " + ("with its certificate" if ready else point), add)
    elif not there.get("HasCertificate"):
        if ready:
            plan.add("create", f"certificate of {h}", "free, renewed by bunny", certificate)
        else:
            plan.add("note", f"hostname {h}", f"exists without a certificate: {point}", changes=False)
    elif force and not there.get("ForceSSL"):
        plan.add("drift", f"HTTPS only on {h}", "off (--fix-drift)", force_ssl)
    else:
        plan.add("note", f"hostname {h}", "exists, with its certificate", changes=False)


def plan_address(plan: Plan, app: dict, env: dict[str, str], record: Save) -> None:
    """The address bunny gave the app, for the project's plain settings."""
    host = next((e["publicHost"] for t in app.get("containerTemplates", [])
                 for e in t.get("endpoints") or [] if e.get("type") == "cdn" and e.get("publicHost")), None)
    empty = [k for k in ("DEPLOY_URL", "AUTH_ISSUER") if not env.get(k)]
    if env.get("APP_URL") and "AUTH_ISSUER" in empty:
        empty.remove("AUTH_ISSUER")  # the server takes APP_URL
    if not host or not empty:
        return
    url = "https://" + host_of(host)

    def run() -> None:
        for key in empty:
            record(key, url)

    then = "commit it and ship again" if "AUTH_ISSUER" in empty else "commit it"
    plan.add("create", f"address {url}", f"{' and '.join(empty)}, into the settings file: {then}", run)


def plan_credentials(plan: Plan, http: Any, env: dict[str, str], name: str, save: Save) -> None:
    """The database's address and a full-access token, for the ones the secrets
    file lacks. Generating a token leaves the others valid (revoking is another
    call, never made here)."""
    missing = [k for k in CREDENTIALS if not env.get(k)]
    if not missing:
        return

    def run() -> None:
        # Asked now and not while planning: the database may be minutes old.
        db = next((x for x in items(http.request("GET", f"{DB}/databases?page=1&perPage=1000")) if x["Name"] == name), None)
        if db is None or not db.get("Id") or not db.get("Url"):
            raise ApiError(f"bunny does not list database {name} with its address yet: run it again in a minute")
        url = db["Url"].rstrip("/")
        if "DATABASE_URL" in missing:
            save("DATABASE_URL", url)  # first: if it cannot be saved, no token is made
        elif host_of(env["DATABASE_URL"]) != host_of(url):
            raise ApiError(f"DATABASE_URL is not the address of database {name}: no token made for it")
        if "DATABASE_AUTH_TOKEN" in missing:
            made = http.request("PUT", f"{DB}/databases/{db['Id']}/auth/generate", {"Authorization": "full-access"})
            if not isinstance(made, dict) or not isinstance(made.get("Token"), str) or not made["Token"]:
                raise ApiError("bunny answered the new token in a shape this script does not know")
            save("DATABASE_AUTH_TOKEN", made["Token"])

    plan.add("create", f"credentials of database {name}", f"{' and '.join(missing)}, into the secrets file", run)


def plan_infra(http: Any, cfg: dict, env: dict[str, str], env_name: str,
               save: Save = nowhere, record: Save = nowhere) -> Plan:
    """`save` writes an encrypted secret, `record` a plain setting."""
    plan = Plan()
    plan_own_secrets(plan, env, save)

    # --- the app (created by `just ship`) -------------------------------------
    app_name = f"{checked_name('service', env.get('DEPLOY_SERVICE'))}-{checked_name('environment', env_name)}"
    apps = items(http.request("GET", f"{MC}/apps?perPage=1000"))
    app = next((a for a in apps if a.get("name") == app_name), None)
    if app is None:
        plan.add("note", f"app {app_name}", "does not exist yet: `just ship` creates it", changes=False)
    else:
        plan.add("note", f"app {app_name}", "exists", changes=False)

    # --- storage zones ----------------------------------------------------------
    zones = cfg.get("storage_zone", [])
    if zones:
        existing = {z.get("Name") for z in items(http.request("GET", f"{CORE}/storagezone?page=1&perPage=1000"))}
        for z in zones:
            name = checked_name("storage zone", value(z, env, "name"))
            region = z.get("region", "DE")
            if name in existing:
                plan.add("note", f"storage zone {name}", "exists", changes=False)
            else:
                body = {"Name": name, "Region": region, "ZoneTier": 0}
                if z.get("s3"):
                    body["StorageZoneType"] = S3_ZONE
                plan.add("create", f"storage zone {name}", f"region {region}, S3 compatible: {bool(z.get('s3'))}",
                         lambda body=body: http.request("POST", f"{CORE}/storagezone", body))
            if z.get("keys"):
                plan_storage_keys(plan, http, env, name, z["keys"], save)

    # --- database ---------------------------------------------------------------
    if "database" in cfg:
        d = cfg["database"]
        name = checked_name("database", value(d, env, "name"))
        if len(name) > DB_NAME_MAX:
            raise ValueError(f"database name {name!r} is longer than bunny's {DB_NAME_MAX} characters")
        region = value(d, env, "region")
        storage = value(d, env, "storage_region")
        if not storage:
            raise ValueError("bunny.toml needs 'storage_region' for the database")
        existing = {x["Name"] for x in items(http.request("GET", f"{DB}/databases?page=1&perPage=1000"))}
        if name in existing:
            plan.add("note", f"database {name}", "exists", changes=False)
        else:
            body = {"Name": name, "StorageRegion": storage, "PrimaryRegions": [region], "ReplicasRegions": [region]}
            plan.add("create", f"database {name}", f"region {region}, stored in {storage}",
                     lambda body=body: http.request("POST", f"{DB}/databases", body))
        plan_credentials(plan, http, env, name, save)

    # --- the app's pull zone: hostnames, settings and edge rules ----------------
    full = http.request("GET", f"{MC}/apps/{app['id']}") if app else None
    if full:
        plan_address(plan, full, env, record)
    hn = cfg.get("hostnames", {})
    rules = cfg.get("edge_rule", [])
    if hn or rules:
        wanted = []
        for var in hn.get("from_env", []):
            for address in env.get(var, "").split(","):  # one, or several
                h = host_of(address.strip())
                if h and h not in wanted:
                    wanted.append(h)
        wanted += [h for h in hn.get("extra", []) if h not in wanted]
        if app is None:
            if wanted:
                plan.add("note", "hostnames", f"{', '.join(wanted)}: need the app first (run `just ship`)", changes=False)
            if rules:
                plan.add("note", "edge rules", f"{len(rules)}: need the app first (run `just ship`)", changes=False)
        else:
            # By id: bunny's pull zone list leaves out the zones of Magic Containers.
            zone_id = next((e["pullZoneId"] for t in full.get("containerTemplates", [])
                            for e in t.get("endpoints") or [] if e.get("type") == "cdn" and e.get("pullZoneId")), None)
            zone = http.request("GET", f"{CORE}/pullzone/{zone_id}") if zone_id else None
            if zone is None:
                plan.add("note", "hostnames and edge rules", "the app's pull zone was not found yet", changes=False)
            else:
                zid = zone["Id"]
                have = {h.get("Value") for h in zone.get("Hostnames") or []}
                public = next((h for h in sorted(have) if h.endswith(".b-cdn.net")), "the endpoint's b-cdn.net address")
                force = hn.get("force_ssl", False)  # true, or the list of the hostnames
                for h in wanted:
                    plan_hostname(plan, http, zone, public, h, force if isinstance(force, bool) else h in force)
                settings = {}
                if "forward_host_header" in hn:
                    settings["AddHostHeader"] = bool(hn["forward_host_header"])
                if "vary_cache_by_hostname" in hn:
                    settings["EnableHostnameVary"] = bool(hn["vary_cache_by_hostname"])
                diff = {k: v for k, v in settings.items() if zone.get(k) != v}

                def change(diff=diff) -> None:
                    http.request("POST", f"{CORE}/pullzone/{zid}", diff)
                    if "EnableHostnameVary" in diff:  # what is cached was shared by every host
                        http.request("POST", f"{CORE}/pullzone/{zid}/purgeCache", {})

                if diff:
                    plan.add("drift", f"pull zone {zid} settings", ", ".join(f"{k}={v}" for k, v in diff.items()) + " (--fix-drift)",
                             change)
                elif settings:
                    plan.add("note", f"pull zone {zid} settings", "as wanted", changes=False)
                plan_edge_rules(plan, http, rules, zone)
    return plan


def render(plan: Plan) -> str:
    sym = {"create": "+", "drift": "~", "note": " "}
    lines = [f"  {sym[a.kind]} {a.what}: {a.detail}".rstrip(": ") for a in plan.actions]
    n = len(plan.pending)
    lines.append(f"{n} change(s) pending" if n else "infrastructure matches deploy/bunny.toml")
    return "\n".join(lines)


def apply_plan(plan: Plan, fix_drift: bool, out=print) -> int:
    done = 0
    for a in plan.actions:
        if a.run is None or not a.changes:
            continue
        if a.kind == "drift" and not fix_drift:
            continue
        out(f"  applying {a.what}")
        a.run()
        done += 1
    return done


def load_env(root: Path, env_name: str, env_file: str | None) -> dict[str, str]:
    env = parse_env((root / "deploy" / f"{env_name}.env").read_text())
    if env_file:
        return {**env, **parse_env(Path(env_file).read_text())}
    secrets = root / "deploy" / f"{env_name}.secrets.env"
    if secrets.exists():
        r = subprocess.run(["sops", "decrypt", "--input-type", "dotenv", "--output-type", "dotenv", str(secrets)],
                           capture_output=True, text=True)
        if r.returncode:
            raise ApiError(f"cannot decrypt {secrets} (is your age key in place?)")
        env.update(parse_env(r.stdout))
    return env


def save_secret(path: Path, key: str, secret: str) -> None:
    """Sets one line of an encrypted dotenv file. The value goes through stdin
    (arguments show in the process list), and sops's own message is not
    repeated, since it could hold the value."""
    r = subprocess.run(["sops", "set", "--value-stdin", str(path), json.dumps([key])],
                       input=json.dumps(secret), capture_output=True, text=True)
    if r.returncode:
        raise ApiError(f"sops could not save {key} in {path} (exit {r.returncode})")


def save_setting(path: Path, key: str, setting: str) -> None:
    """Sets one line of a plain settings file, where the empty one is."""
    lines = path.read_text().splitlines()
    at = [i for i, line in enumerate(lines) if line.strip() == f"{key}="]
    if len(at) != 1:
        raise ApiError(f"{path} needs one empty line '{key}=' to save {setting} in")
    lines[at[0]] = f"{key}={setting}"
    path.write_text("\n".join(lines) + "\n")


def main(argv: list[str] | None = None, http_factory: Callable[[str], Any] = Http) -> int:
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    mode = p.add_mutually_exclusive_group(required=True)
    mode.add_argument("--plan", action="store_true")
    mode.add_argument("--apply", action="store_true")
    p.add_argument("--env", default="production")
    p.add_argument("--env-file", help="dotenv file with the secrets already decrypted (ship.sh passes its own)")
    p.add_argument("--fix-drift", action="store_true", help="with --apply: also change settings that differ")
    p.add_argument("--root", default=str(Path(__file__).resolve().parent.parent))
    a = p.parse_args(argv)
    root = Path(a.root)
    try:
        cfg = tomllib.loads((root / "deploy" / "bunny.toml").read_text())
        env = load_env(root, a.env, a.env_file)
        if not env.get("DEPLOY_BUNNY_API_KEY"):
            raise ApiError(f"DEPLOY_BUNNY_API_KEY is missing from the secrets file: `just secrets {a.env}`")
        http = http_factory(env["DEPLOY_BUNNY_API_KEY"])
        secrets = root / "deploy" / f"{a.env}.secrets.env"
        settings = root / "deploy" / f"{a.env}.env"
        files = {} if a.env_file else {
            "save": lambda key, secret: save_secret(secrets, key, secret),
            "record": lambda key, setting: save_setting(settings, key, setting),
        }
        plan = plan_infra(http, cfg, env, a.env, **files)
        print(render(plan))
        if a.plan:
            return 2 if plan.pending else 0
        apply_plan(plan, a.fix_drift)
        return 0
    except (ApiError, ValueError, OSError, KeyError) as e:
        print(f"bunny-apply: {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
