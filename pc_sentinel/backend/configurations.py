"""Per-edition named configurations. User data stays outside the installer tree."""
import json
import sqlite3
import time
from contextlib import closing

from fastapi import HTTPException
from . import preferences


KEYS = {"sentinel.fanNames","sentinel.fanGraphs.v1", "sentinel.overviewLayout", "sentinel.hiddenSensors", "sentinel.alerts",
        "sentinel.types", "sentinel.openGroups", "fan.monitor.hidden", "fan.monitor.idle",
        "fan.monitor.learn", "fan.monitor.refs"}


def checked(data):
    if not isinstance(data, dict) or set(data) != {"schema", "local", "prefs", "lights"} or data["schema"] != 1:
        raise HTTPException(422, "Unsupported configuration format.")
    local, prefs, lights = data["local"], data["prefs"], data["lights"]
    if (not isinstance(local, dict) or len(local) > 256 or not isinstance(lights, list) or len(lights) > 512
            or not isinstance(prefs, dict) or set(prefs) - {"pages", "hide_cooling_without_fans"}):
        raise HTTPException(422, "Invalid configuration settings.")
    try:
        preferences.validate(prefs)
        for key, value in local.items():
            if key not in KEYS and not key.startswith("sentinel.fanCurve.v1:"):
                raise ValueError()
            if not isinstance(value, str) or len(key) > 256:
                raise ValueError()
            json.loads(value)
        for light in lights:
            if not isinstance(light, dict) or set(light) != {"device", "zone", "count", "color"}:
                raise ValueError()
            if (not isinstance(light["device"], str) or type(light["zone"]) is not int or light["zone"] < 0
                    or type(light["count"]) is not int or not 1 <= light["count"] <= 65535
                    or not isinstance(light["color"], str) or len(light["color"]) != 7 or not light["color"].startswith("#")
                    or any(c not in "0123456789abcdefABCDEF" for c in light["color"][1:])):
                raise ValueError()
        payload = json.dumps(data, allow_nan=False, separators=(",", ":"))
    except (TypeError, ValueError, RecursionError):
        raise HTTPException(422, "Check the fan and display settings before saving.") from None
    if len(payload) > 262144:
        raise HTTPException(413, "This configuration is too large to save.")
    return payload


def library(operation):
    try:
        path = preferences.path().with_name("sentinel_configurations.sqlite3")
        path.parent.mkdir(parents=True, exist_ok=True)
        with closing(sqlite3.connect(path, timeout=3)) as db, db:
            db.row_factory = sqlite3.Row
            db.execute("CREATE TABLE IF NOT EXISTS configs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, "
                       "name_key TEXT UNIQUE NOT NULL, saved INTEGER NOT NULL, payload TEXT NOT NULL)")
            return operation(db)
    except sqlite3.IntegrityError:
        raise HTTPException(409, "That name is already used. Choose another name.") from None
    except (OSError, sqlite3.Error, ValueError):
        raise HTTPException(503, "Configuration library unavailable. Your saved profiles were not replaced.") from None


def name_fields(body):
    name = body.get("name")
    if not isinstance(name, str) or not 1 <= len(name.strip()) <= 60 or not name.strip().isprintable():
        raise HTTPException(422, "Enter a name between 1 and 60 characters.")
    return name.strip(), name.strip().casefold()


def register(app):
    @app.get("/api/configurations")
    def listing():
        return library(lambda db: [dict(row) for row in db.execute("SELECT id,name,saved FROM configs ORDER BY id DESC")])

    @app.post("/api/configurations")
    def save(body: dict):
        name, key = name_fields(body)
        payload = checked(body.get("data"))
        def insert(db):
            cursor = db.execute("INSERT INTO configs(name,name_key,saved,payload) VALUES(?,?,?,?)",
                                (name, key, int(time.time()), payload))
            return {"id": cursor.lastrowid, "name": name}
        return library(insert)

    @app.get("/api/configurations/{number}")
    def get(number: int):
        def read(db):
            row = db.execute("SELECT name,payload FROM configs WHERE id=?", (number,)).fetchone()
            if not row:
                raise HTTPException(404, "Configuration not found.")
            data = json.loads(row["payload"])
            checked(data)
            return {"name": row["name"], "data": data}
        return library(read)

    @app.post("/api/configurations/{number}/rename")
    def rename(number: int, body: dict):
        name, key = name_fields(body)
        def update(db):
            if not db.execute("UPDATE configs SET name=?,name_key=? WHERE id=?", (name, key, number)).rowcount:
                raise HTTPException(404, "Configuration not found.")
            return {"name": name}
        return library(update)
