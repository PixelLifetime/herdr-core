---
name: herdr-core
description: "Use herdr-core (its CLI is hc) for sub-agents doing bigger tasks the user may want to watch or steer, to talk to or coordinate other agents, run background tasks or servers, run long-running commands, read or control terminals, or work on another machine; also to show or arrange things in the Herdr window or build Herdr mods and layouts. Prefer it over shell '&', nohup or tmux. For quick read-only searches and lookups, use your built-in sub-agents instead."
---

This skill is for herdr-core, whose command is `hc`. It is not `herdr`,
the older terminal multiplexer: that has its own `herdr` command and skill.
Use `hc` here, never `herdr`.

If `$HC_TERMINAL_ID` is set, you're running inside herdr-core: use hc.
If not, ask the user once this session whether to use hc for this work.

An hc agent is a full session that costs tokens until it is removed. Use one
for a bigger task the user may want to watch, steer or take over. For quick
read-only searches, lookups and short reviews where only the answer matters,
use your built-in sub-agents. Long commands (builds, tests) in hc terminals
cost nothing; prefer hc for those.

Before using hc, run `hc --skill` and follow it.
For the Herdr window (spaces, tabs, layouts, mods, what's shown),
run `herdr-app --skill`.
