#!/usr/bin/env python3
"""Regenerate deterministic compiler data from the retained dated API snapshot."""
import json, pathlib, re
ROOT = pathlib.Path(__file__).resolve().parents[1]
DUMP = ROOT / "spikes/roblox/API-Dump.json"
OUT = ROOT / "data"

def write(name, value):
    (OUT / name).write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n")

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
    write("events.json", {"provenance":provenance,"events":events,"gated":["Misprediction","Rollback","RobloxGuiFocusedChanged"]})
    # Only ordinary game-script services are auto-injectable. The API Service tag
    # alone includes hundreds of internal/RobloxScriptSecurity classes.
    security = {"None", "LocalUserSecurity"}
    services = sorted(c["Name"] for c in classes if "Service" in c.get("Tags",[]) and not any(t in c.get("Tags",[]) for t in ["Deprecated","NotCreatable","Internal"]) and c.get("Source","") != "RobloxScriptSecurity")
    # The dump has no top-level service security. Restrict to the public
    # globalTypes definition's GetService overloads as a second oracle.
    definitions = (ROOT / "spikes/analyze/globalTypes.d.luau").read_text()
    public = set(re.findall(r'GetService\(self,\s*name:\s*"([^\"]+)"\)', definitions))
    if public: services = sorted(set(services) & public)
    write("services.json", {"provenance":provenance,"services":services,"note":"API Service tag intersected with public analyzer GetService overloads; internal services excluded."})
    server = {"ServerStorage","ServerScriptService","DataStoreService","MemoryStoreService","MessagingService"}
    client = {"UserInputService","ContextActionService","GuiService","StarterGui"}
    write("sides.json", {"provenance":provenance,"status":"initial, revisit","services":{s:{"sides":["server"] if s in server else ["client"] if s in client else ["server","client"],"verified":False} for s in services}})
    ancestors = {}
    def creatable(name):
        if name in ancestors: return ancestors[name]
        c=by_name.get(name)
        tags=c.get("Tags",[]) if c else []
        result=bool(c) and not any(t in tags for t in ["NotCreatable","Service"]) and not name.startswith("Internal")
        ancestors[name]=result
        return result
    write("instance-classes.json", {"provenance":provenance,"classes":sorted(n for n in by_name if creatable(n))})
    globals_set = set(re.findall(r'^declare (?:function|const) ([A-Za-z_]\w*)', definitions, re.M))
    globals_set |= set(re.findall(r'^declare ([A-Za-z_]\w*):', definitions, re.M))
    globals_set |= {"game","workspace","script","shared","self","true","false","nil","typeof","type","require"}
    globals_set |= {c["Name"] for c in classes if "Service" not in c.get("Tags",[]) and not any(t in c.get("Tags",[]) for t in ["NotCreatable","Deprecated"])}
    globals_set |= {e["Name"] for e in dump.get("Enums",[])}
    write("reserved-globals.json", {"provenance":provenance,"names":sorted(globals_set)})
    write("keywords.json", {"schemaVersion":1,"contextual":True,"headers":["extends","className","name","tags","dynamic","tracked","pooled","service"],"declarations":["var","func","private","static","override","reactive","signal","on","enum","struct"],"body":["is","match","case"],"order":["before","after","priority"],"annotations":["server","client","ready"],"reservedPluginAnnotations":["remote","replicated","component"],"luau":["and","break","do","else","elseif","end","false","for","function","if","in","local","nil","not","or","repeat","return","then","true","until","while","continue","type","export"],"note":"Contextual keywords remain valid identifiers outside their declaration positions."})
    print("Generated events, services, sides, instance classes, reserved globals and keywords.")
if __name__ == "__main__": main()
