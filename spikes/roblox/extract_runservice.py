#!/usr/bin/env python3
import json
from pathlib import Path

source = Path(__file__).with_name("API-Dump.json")
data = json.loads(source.read_text(encoding="utf-8"))
run_service = next(c for c in data["Classes"] if c["Name"] == "RunService")
events = sorted((m for m in run_service["Members"] if m["MemberType"] == "Event"), key=lambda m: m["Name"])
print(f"API dump schema Version={data.get('Version')}; RunService events={len(events)}")
for event in events:
    params = ", ".join(f"{p['Name']}: {p['Type']['Name']}" for p in event.get("Parameters", []))
    print(
        f"{event['Name']}({params}) | Security={event.get('Security', '<missing>')}"
        f" | ThreadSafety={event.get('ThreadSafety', '<missing>')}"
        f" | Tags={','.join(event.get('Tags', [])) or '—'}"
    )
