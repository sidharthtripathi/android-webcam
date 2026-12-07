# MintCam — Codex handoff

**Specification revision:** 1.0 | 2026-12-07 | Status: design ready; hardware validation pending.

Build a quality-first, watermark-free Android camera studio for Linux Mint, with no installed phone app. Reuse official scrcpy, GStreamer, GTK and Linux media infrastructure rather than writing a camera stack. Target Redmi HyperOS 3 / Android 15, Mint 22.3 Cinnamon x86_64, i5-14400, 16 GB RAM; exact phone model and enabled GPU unknown.

## Read in this order

1. [AGENTS.md](AGENTS.md) — mandatory coding rules and first task.
2. [REQUIREMENTS.md](REQUIREMENTS.md) — user-facing contract.
3. [ARCHITECTURE.md](ARCHITECTURE.md) — implementation design, limitations and interfaces.
4. [DEPENDENCIES.md](DEPENDENCIES.md) — allowed upstreams, verification and setup.
5. [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md) — phase gates and deliverables.
6. [TEST_PLAN.md](TEST_PLAN.md) — real-device diagnostics and benchmark protocol.
7. [RESEARCH.md](RESEARCH.md) and [SOURCES.md](SOURCES.md) — decisions and primary references.
8. [FUTURE_WORK.md](FUTURE_WORK.md) — deliberately deferred improvements.

## Start here

Extract this folder into the root of an empty Git repository (or inspect an existing repository before merging). Open that directory in Codex. Give it the following prompt:

> Read AGENTS.md and all Markdown specifications. Build only phases 0 and 1 of IMPLEMENTATION_PLAN.md: a reproducible diagnostics CLI and official scrcpy baseline. Inspect my actual Linux environment and connected Redmi, verify upstream versions and licenses, and implement and run all safe local tests. Ask me only for physical actions or privileged changes that require my approval. Record commands, results, logs, limitations and missing hardware evidence in PHASE_1_REPORT.md. Do not install an Android APK, fork scrcpy, implement a private protocol, build the full GUI or proceed to phase 2 without reporting the baseline and my approval. If hardware is unavailable, provide runnable scripts and clearly label tests NOT RUN. Do not fabricate evidence.

## Core decision

Official scrcpy executable → dedicated raw V4L2 loopback → Rust/GStreamer transforms → dedicated processed V4L2 loopback. Phone mic → scrcpy audio playback → isolated PipeWire route. Original recording uses scrcpy's own packet muxer; processed recording uses GStreamer. GTK4 is the GUI. First prove the conservative pipeline, then optimize only measured bottlenecks.

The v1 original recording is session-scoped because stock scrcpy's recording option is supplied at launch. Independent start/stop without any camera interruption is a future gate, not a fake v1 promise. No guarantee of stock camera parity, 4K, screen-off capture, HDR, or hardware acceleration until tested. The documents are a design handoff, not an implementation or actual hardware test report.
