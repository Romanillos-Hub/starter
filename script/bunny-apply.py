#!/usr/bin/env python3
"""Make the bunny.net account match deploy/bunny.toml.

    script/bunny-apply.py --plan  [--env production]   show the differences
    script/bunny-apply.py --apply [--env production]   create what is missing

Idempotent: a second --apply finds nothing to do. It only creates. Settings
that differ on an existing pull zone are reported, and changed only with
--fix-drift. The Magic Containers app is created by `just ship`, so here it is
only looked up (hostnames need it).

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


def plan_infra(http: Any, cfg: dict, env: dict[str, str], env_name: str) -> Plan:
    plan = Plan()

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
                continue
            body = {"Name": name, "Region": region, "ZoneTier": 0}
            if z.get("s3"):
                body["IsS3Enabled"] = True
            plan.add("create", f"storage zone {name}", f"region {region}, S3 compatible: {bool(z.get('s3'))}",
                     lambda body=body: http.request("POST", f"{CORE}/storagezone", body))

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

    # --- hostnames of the app's pull zone --------------------------------------
    hn = cfg.get("hostnames")
    if hn:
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
        else:
            full = http.request("GET", f"{MC}/apps/{app['id']}")
            # By id: bunny's pull zone list leaves out the zones of Magic Containers.
            zone_id = next((e["pullZoneId"] for t in full.get("containerTemplates", [])
                            for e in t.get("endpoints") or [] if e.get("type") == "cdn" and e.get("pullZoneId")), None)
            zone = http.request("GET", f"{CORE}/pullzone/{zone_id}") if zone_id else None
            if zone is None:
                plan.add("note", "hostnames", "the app's pull zone was not found yet", changes=False)
            else:
                zid = zone["Id"]
                have = {h.get("Value") for h in zone.get("Hostnames") or []}
                public = next((h for h in sorted(have) if h.endswith(".b-cdn.net")), "the endpoint's b-cdn.net address")
                for h in wanted:
                    if h in have:
                        plan.add("note", f"hostname {h}", "exists", changes=False)
                    else:
                        plan.add("create", f"hostname {h}", f"on pull zone {zid}; point DNS (CNAME {public}) then request its certificate",
                                 lambda h=h: http.request("POST", f"{CORE}/pullzone/{zid}/addHostname", {"Hostname": h}))
                settings = {}
                if "forward_host_header" in hn:
                    settings["AddHostHeader"] = bool(hn["forward_host_header"])
                if "vary_cache_by_hostname" in hn:
                    settings["EnableHostnameVary"] = bool(hn["vary_cache_by_hostname"])
                diff = {k: v for k, v in settings.items() if zone.get(k) != v}
                if diff:
                    plan.add("drift", f"pull zone {zid} settings", ", ".join(f"{k}={v}" for k, v in diff.items()) + " (--fix-drift)",
                             lambda diff=diff: http.request("POST", f"{CORE}/pullzone/{zid}", diff))
                elif settings:
                    plan.add("note", f"pull zone {zid} settings", "as wanted", changes=False)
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
            raise ApiError("DEPLOY_BUNNY_API_KEY is missing from the secrets file")
        http = http_factory(env["DEPLOY_BUNNY_API_KEY"])
        plan = plan_infra(http, cfg, env, a.env)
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
