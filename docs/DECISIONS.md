# Decisions

The implementation plan is authoritative. Entries below record environment discoveries and choices not already fixed by it; each includes how to reverse the choice.

## D001 — Verify tool pins on the actual runner
- Question: The feasibility host was Debian 13 / Node 20; this checkout runs Debian 12 / Node 22. Are pinned tools available?
- Choice: Retain the requested pins where available, use Cargo with at most two jobs, and record exact installed versions. Never silently substitute an unverified tool.
- Reason: Reproducibility and the plan’s resource limits.
- How to flip: Update `scripts/setup-tools.sh` and the toolchain pins together after a successful setup/check run.

## D002 — Retain supplied vendor repositories
- Question: Expected `runtime/vendor` modules are absent, but original owner-supplied sources exist under `vendor/`.
- Choice: Preserve both original directories and copy the exact modules and license texts into `runtime/vendor/`; isolate API differences in Maid/Signal adapters. Do not download a replacement.
- Reason: The owner has supplied the third-party code already.
- How to flip: Owner replaces the runtime copies with approved revisions and records provenance.
