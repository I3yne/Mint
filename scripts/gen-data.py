#!/usr/bin/env python3
"""Regenerate deterministic compiler data from the retained dated API snapshot."""
import json, pathlib, re
ROOT = pathlib.Path(__file__).resolve().parents[1]
DUMP = ROOT / "spikes/roblox/API-Dump.json"
OUT = ROOT / "data"

def write(name, value):
    # newline="" so Windows does not turn every LF into CRLF: `check-data.sh`
    # compares these files byte-for-byte, and they are LF in the index.
    (OUT / name).write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", newline="")

def main():
    OUT.mkdir(exist_ok=True)
    dump = json.loads(DUMP.read_text())
    classes = dump["Classes"]
    by_name = {c["Name"]: c for c in classes}
    provenance = {"source": "spikes/roblox/API-Dump.json", "snapshotCommit": "84e5cc5fd8405e75c9f8c70116e450aef327ff56", "snapshotDate": "2026-10-27", "schemaVersion": dump["Version"], "engineVersion": None}
    def luau_type(t):
        category, name = t.get("Category"), t.get("Name")
        if category == "Primitive": return {"bool":"boolean","double":"number","float":"number","int":"number","int64":"number"}.get(name,name)
        if category == "Enum": return "Enum." + name
        return name
    runservice = by_name["RunService"]
    allowed = {"Heartbeat", "Stepped", "RenderStepped", "PreRender", "PreAnimation", "PreSimulation", "PostSimulation"}
    events = []
    for member in runservice["Members"]:
        if member["MemberType"] != "Event" or member["Name"] not in allowed: continue
        name = member["Name"]
        sides = ["client"] if name in {"RenderStepped", "PreRender"} else ["server", "client"]
        events.append({"name": name, "kind": "runservice", "sides": sides,
                       "params": [{"name":p["Name"],"type":luau_type(p["Type"])} for p in member["Parameters"]],
                       "signature_note": "Parameters from API dump; side availability requires Studio verification.",
                       "verified": False, "threadSafety": member.get("ThreadSafety"), "security": member.get("Security")})
    for name in ["PreStartup", "Startup", "PostStartup"]:
        events.append({"name":name,"kind":"phase","sides":["server","client"],"params":[],"signature_note":"Mint bootstrap phase, not a Roblox event.","verified":True})
    events.append({"name":"Shutdown","kind":"phase","sides":["server"],"params":[],"signature_note":"Mint server BindToClose phase; platform timing requires Studio verification.","verified":False})
    write("events.json", {"provenance":provenance,"events":events,"gated":["Misprediction","Rollback","RobloxGuiFocusedChanged"]})
    # Per plan section 6.7 this is the API dump Service-tagged set.  The
    # tag alone does not establish script security or side availability.
    services = sorted(c["Name"] for c in classes if "Service" in c.get("Tags", []))
    write("services.json", {"provenance":provenance,"services":services,"note":"API Service-tagged classes; security and side availability are not verified by this list."})
    server = {"ServerStorage","ServerScriptService","DataStoreService","MemoryStoreService","MessagingService"}
    client = {"UserInputService","ContextActionService","GuiService","StarterGui"}
    # Side facts only ServerStorage/ServerScriptService/etc. are asserted here;
    # everything else is the documented "initial, revisit" default. Studio round 1
    # (0.745.0.7451137) confirmed the RunService event sides used by Mint and the
    # two gated prediction events; see docs/roblox-runservice-events.md.
    #
    # S13 (Studio 0.745.0.7451137): `game:GetService(name)` succeeded for these six
    # on a server Script and a client LocalScript, and on the client ServerStorage
    # exists but its children are not replicated. That establishes *lookup*, not
    # *usability*: a service can be fetchable on a side and still be unusable there.
    # So `verified` is only set for services whose lookup result matches the sides
    # we already assert, and the note records exactly what was and was not shown.
    lookup_verified = {
        "RunService": "GetService succeeded on server and client; sides match.",
        "Players": "GetService succeeded on server and client; sides match.",
        "UserInputService": "GetService succeeded on client; sides match (client-only).",
        "ContextActionService": "GetService succeeded on client; sides match (client-only).",
        "ReplicatedStorage": "GetService succeeded on server and client; sides match.",
        "ServerStorage": "GetService succeeded on server, and on the client the service exists but its children are not replicated. Lookup only: server-side usability is asserted, client usability is not.",
    }
    write("sides.json", {
        "provenance": provenance,
        "status": "initial, revisit",
        "notes": {
            "runserviceEvents": "Studio 0.745.0.7451137: Heartbeat/PreAnimation/PreSimulation/PostSimulation/Stepped connect on both sides; RenderStepped/PreRender are client-only (a server connect errors); Misprediction cannot connect (capability PluginOrOpenCloud); Rollback connects on both sides but was never observed firing.",
            "gated": "Misprediction (unconnectable) and Rollback (never observed firing) stay unexposed; RobloxGuiFocusedChanged was not attempted (Roblox internal).",
            "registry": "clientWaitForChild = false is the Studio-verified default: direct shared requires did not race in normal Play.",
            "services": "Studio 0.745.0.7451137 (S13): GetService succeeded for RunService, Players, UserInputService, ContextActionService, ServerStorage and ReplicatedStorage on both a server Script and a client LocalScript, and on the client ServerStorage exists but its children are not replicated. That verifies lookup and the asserted sides for those six; it does NOT verify usability on a side, and the other 338 entries remain unverified."
        },
        "services": {s: {
            "sides": ["server"] if s in server else ["client"] if s in client else ["server", "client"],
            "verified": s in lookup_verified,
            **({"note": lookup_verified[s]} if s in lookup_verified else {}),
        } for s in services}
    })
    ancestors = {}
    def creatable(name):
        if name in ancestors: return ancestors[name]
        c=by_name.get(name)
        tags=c.get("Tags",[]) if c else []
        result=bool(c) and not any(t in tags for t in ["NotCreatable","Service"]) and not name.startswith("Internal")
        ancestors[name]=result
        return result
    write("instance-classes.json", {"provenance":provenance,"classes":sorted(n for n in by_name if creatable(n))})
    definitions = (ROOT / "spikes/analyze/globalTypes.d.luau").read_text()
    globals_set = set(re.findall(r'^declare (?:function|const) ([A-Za-z_]\w*)', definitions, re.M))
    globals_set |= set(re.findall(r'^declare ([A-Za-z_]\w*):', definitions, re.M))
    globals_set |= {"game","workspace","script","shared","self","true","false","nil","typeof","type","require"}
    globals_set |= {c["Name"] for c in classes if "Service" not in c.get("Tags",[]) and not any(t in c.get("Tags",[]) for t in ["NotCreatable","Deprecated"])}
    globals_set |= {e["Name"] for e in dump.get("Enums",[])}
    write("reserved-globals.json", {"provenance":provenance,"names":sorted(globals_set)})
    extern_types = set(re.findall(r'^declare extern type ([A-Za-z_]\w*)', definitions, re.M))
    exported_aliases = set()
    for match in re.finditer(r'^export type ([A-Za-z_]\w*)(?:<([^>]*)>)?\s*=', definitions, re.M):
        alias_name, type_params = match.group(1), match.group(2)
        if not type_params or all("=" in param for param in type_params.split(",")):
            exported_aliases.add(alias_name)
    valid_bare_types = extern_types | exported_aliases
    api_classes = {
        c["Name"]
        for c in classes
        if not c["Name"].startswith("Internal") and "Deprecated" not in c.get("Tags", [])
    }
    api_datatypes = set()
    for c in classes:
        for member in c.get("Members", []):
            refs = []
            if "ValueType" in member:
                refs.append(member["ValueType"])
            if "ReturnType" in member and isinstance(member["ReturnType"], dict):
                refs.append(member["ReturnType"])
            for param in member.get("Parameters", []):
                if "Type" in param:
                    refs.append(param["Type"])
            for ref in refs:
                if isinstance(ref, dict) and ref.get("Category") == "DataType":
                    api_datatypes.add(ref["Name"].rstrip("?"))
    roblox_types = sorted(
        (api_classes | api_datatypes | {"RBXScriptSignal", "RBXScriptConnection", "RaycastResult", "EnumItem"})
        & valid_bare_types
    )
    write(
        "roblox-types.json",
        {
            "provenance": provenance,
            "types": roblox_types,
            "note": "Non-deprecated Roblox Instance classes and DataTypes from API-Dump.json verified against globalTypes.d.luau bare exported types.",
        },
    )
    write("keywords.json", {"schemaVersion":1,"contextual":True,"headers":["extends","className","name","tags","dynamic","tracked","pooled","service","package","use","implements"],"declarations":["var","func","private","static","override","reactive","signal","on","enum","struct","interface","has","delegates","requires"],"body":["is","match","case","replicate"],"order":["before","after","priority"],"annotations":["server","client","ready"],"reservedPluginAnnotations":["remote","replicated","component","bind"],"luau":["and","break","do","else","elseif","end","false","for","function","if","in","local","nil","not","or","repeat","return","then","true","until","while","continue","type","export"],"note":"Contextual keywords remain valid identifiers outside their declaration positions."})
    print("Generated events, services, sides, instance classes, reserved globals, roblox types and keywords.")
if __name__ == "__main__": main()
