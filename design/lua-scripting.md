# Lua scripting

Status: **design, not started.** Embeds Lua in silvermere so content can carry behaviour:
weapon procs, special attacks, quests, world events. Fork-only. Builds on
[content-monsters-spells.md](content-monsters-spells.md), which makes the records these
scripts attach to.

- [Summary](#summary)
- [Why silvermere is a good host](#why-silvermere-is-a-good-host)
- [Rust or Lua: the rule](#rust-or-lua-the-rule)
- [Architecture](#architecture)
- [Hooks and tiers](#hooks-and-tiers)
- [Budgets, profiling and the circuit breaker](#budgets-profiling-and-the-circuit-breaker)
- [Determinism and the sandbox](#determinism-and-the-sandbox)
- [Script state](#script-state)
- [Scripts in content](#scripts-in-content)
- [Engine features scripts need](#engine-features-scripts-need)
- [Worked example: the western caravan](#worked-example-the-western-caravan)
- [Processing cost](#processing-cost)
- [Order of work](#order-of-work)
- [Risks](#risks)
- [Decisions](#decisions)
- [Open questions](#open-questions)

## Summary

Today every new fork mechanic is a fork ability plus engine code (Spellstrike, OFFHAND,
the Armsman's maneuvers), and stock-style scripts (text blocks of `:`-separated clauses)
can only check and give things. This design adds Lua scripts that content attaches to
records and to world events, running on the engine thread against a typed API, with
budgets set by how often a hook runs.

The goal: the next special weapon, boss, quest or roaming event is a script and some
content, not an engine change.

## Why silvermere is a good host

- **One thread, one world.** The engine handles one input at a time and nothing else
  mutates game state (`crates/silvermere-engine/src/event_loop.rs`). One Lua VM on that
  thread needs no locking.
- **Crash isolation exists.** Each input already runs inside `catch_unwind`; a script
  error is caught and logged the same way.
- **Seeded randomness.** `World::rng` is a `SeededRng`; scripts roll the same dice, so
  tests and replays stay deterministic.
- **Dependencies allow it.** `mlua` and Lua are MIT, which `deny.toml` permits.
  `forbid(unsafe_code)` covers our crates, not a dependency's internals. The build already
  compiles C (`cc`, `libsqlite3-sys`), so a vendored Lua adds no new toolchain.
- **Timers exist.** The scheduler (`scheduler.rs`) runs every engine cycle as a timer on a
  1-second tick; script events fit on the same queue.

## Rust or Lua: the rule

| In Rust | In Lua |
|---|---|
| Engine-wide rules: blow resolution, energy, what tactics do in general, spell casting paths | Behaviour attached to particular content: a weapon's proc, a monster's special attack, Mjolnir's throw, the Gavel's burn, a boss's phases |
| Anything the balance sim or the faithfulness tests must check | Quests, scenarios, roaming events, puzzle rooms |
| The generic features scripts call (sides, routes, temporary shops) | How a scenario uses them |

Frequency isn't the line: a blow hook on one weapon is fine in Lua (see
[Processing cost](#processing-cost)). The line is whether the rule is the game's or a
piece of content's.

## Architecture

- **A `silvermere-script` crate** wrapping `mlua`, depending on `-types` and `-rules`.
  The engine owns one VM.
- **Lua version:** Lua 5.4 (most familiar to MUD builders) or Luau (sandboxing and a
  per-call interrupt built in). See [Open questions](#open-questions).
- **Borrowing the world.** A hook lends `&mut World` to the script for exactly one call,
  through `mlua`'s scoped borrows. Nothing in Lua can hold the world after the call
  returns.
- **The API goes through the engine's helpers** (`tell_user`, `room_say`, blow
  resolution, `move_monster`, the persistence requests), never straight into records, so
  every rule and save path still applies.
- **Handles, not records.** Scripts see `player`, `monster`, `room`, `item` handles that
  look the thing up on each use; a handle to something gone returns nil.

## Hooks and tiers

The hook decides the tier, not the script. A weapon's `on_hit` is always the blow tier.

| Tier | Hooks | Budget (proposed) | What the script may do |
|---|---|---|---|
| **Blow** | on hit, on miss, on being hit, building a blow | ~10,000 instructions | change this blow (damage, element, crit), add a short effect to the target, send a combat line |
| **Action** | a throw, a maneuver, a cast, using an item, a command | ~100,000 | the above, plus area hits, knockdowns, effects on several monsters, spawning |
| **Event** | death, entering or leaving a room, quest steps, timers, world behaviour | ~1,000,000 | the full API: items, teleport, spawning, movement, shops, quest state, scheduling later events |

Calling something above the hook's tier (`teleport` from a blow hook) is an error,
logged, and ignored. This keeps scripts from breaking half-finished engine state, such as
a round in progress.

Hook points, each a few lines in an existing engine file that do nothing when no script
is registered:

| Hook | Where |
|---|---|
| a new command | `commands/input.rs`, beside `try_offhand` / `try_vanish` |
| enter / leave a room | `movement/` |
| use / throw an item | `items/`, the Armsman's THROW |
| blow landed / missed / taken | `combat/attack.rs` |
| round start / end | `combat/autocombat.rs` |
| monster death | `combat/kill_monster.rs` |
| spell cast | `spells/cast.rs` |
| timers | `scheduler.rs` |
| a `lua <name>` clause in a stock-style text block | `scripts/actions.rs` |

## Budgets, profiling and the circuit breaker

- **Instructions, not time.** Lua 5.4's count hook and Luau's interrupt count VM
  instructions, so a script is cut off at the same point on a dev box, a slow VPS and in
  tests. A wall-clock limit stays as a backstop.
- **Pay only where used.** Scripts attach to records. A blow by a weapon with no script
  costs one lookup; no global script runs over every attack.
- **Per-script counters:** calls, total instructions, worst call, budget hits,
  allocations. A sysop command lists the top scripts.
- **Frequency watch:** flag a script that's cheap per call but called far more often than
  its tier expects.
- **Circuit breaker:** a script that hits its budget repeatedly in a window is switched
  off. Its hook becomes a no-op, the game carries on with stock behaviour, and sysops are
  alerted through the metrics and admin channels. A sysop re-enables it after a fix.
- **Memory:** a cap on the whole VM, and allocations counted per script.

## Determinism and the sandbox

- `math.random` is replaced by the world's RNG; `os`, `io`, `require`, `load` with source
  strings, and `debug` are removed. Time comes from the game clock.
- No file, network or database access: writes go through the world and the persistence
  worker.
- Scripts are sysop-authored content, never player-supplied.
- The differential harness runs on stock data with no scripts, so it's unaffected.

## Script state

- **Saved state:** a key-value store per character, per monster kind and per world, in a
  new table (SQLite and PostgreSQL migrations, `docs/schema.md` regenerated), saved
  through the persistence worker like evil points and pets. Values are strings, numbers,
  booleans and small tables.
- **Running state:** short-lived effects (a burn's rounds, an ambush in progress) stay in
  memory, and a scenario can save a checkpoint so it resumes after a restart.

## Scripts in content

- Scripts live in `content/scripts/*.lua`, embedded at build like the TOML.
- TOML records name them:

  ```toml
  [[item]]
  number  = 9300
  name    = "Mjolnir"
  scripts = { on_throw = "mjolnir.throw" }

  [[monster]]
  number  = 9400
  scripts = { on_death = "caravan.guard_died" }

  [[event]]
  name    = "western_caravan"
  every   = "2h"
  script  = "caravan.start"
  ```

- `content check` compiles every script, checks every name a record uses exists, and
  checks each function only calls what its hook's tier allows (as far as a static look
  can tell).
- A sysop command reloads scripts without a restart.

## Engine features scripts need

Scripts call these; they're Rust, general, and built once. They come from what the
caravan needs, but none is caravan-specific.

| Feature | Today | What to build | Size |
|---|---|---|---|
| **Sides** | monsters pick targets from visible players only (`monster_ai::choose`); hunters can chase and attack another monster | every monster gets a side (hostile, Imperial, caravan, neutral, ...); target choice includes monsters of opposing sides | medium |
| **Combat away from players** | the monster round loops over players and gives turns to monsters in each player's room (`monsters/combat_ai.rs`), so an empty room never fights | a room fights whenever it holds combatants of opposing sides, player or not | medium-large |
| **Routes** | `move_monster` moves through exits with gates, lines and followers | `walk_route(monster, rooms, pace)` with followers coming along, and a hook on arrival | small |
| **Temporary shops** | a shop is a room's `shopnum` with fixed stock | attach a shop to a room for a time, with generated stock, and take it away | small-medium |
| **Players and sides** | - | attacking a friendly-side monster is refused or marks you hostile; hostile monsters attack players defending a side | small-medium |
| **Real monsters in content** | new monsters are NPC copies | [content-monsters-spells.md, step 3](content-monsters-spells.md#order-of-work) | medium |

**Fights nobody watches.** A script chooses per scenario how an unwatched fight runs:

- **Full:** blow by blow, as if a player were there. Honest: a player arriving mid-fight
  sees it in progress.
- **Resolved:** with no player in the room, roll the outcome from a table and apply
  deaths, switching to full combat if a player arrives. Hits a balance target exactly and
  costs nothing.

## Worked example: the western caravan

### The setting

A new **western gate** in Silvermere (a `[[room_change]]` adding an exit to a stock
room), a road north-west to a small **outpost town**, a few new areas around it, and an
**Imperial Army encampment** on or near the road. Rooms and exits are content that works
today.

### The behaviour

1. **Every 2 hours** a caravan spawns in the outpost: three guards and two wagons.
2. It walks a fixed route down the road and into Silvermere.
3. In certain lair rooms along the road, monsters spawn and attack the caravan: the
   guards and the wagons, whether or not players are there.
4. Each ambush has about a **65% chance to kill a guard**, and each dead guard makes the
   next ambush worse. Without players helping, the caravan probably doesn't reach
   Silvermere.
5. If it arrives, it sets up **shops in the town square and the park**, selling random
   items, for **45 minutes**, then packs up and heads for the dwarves.

### Content

- Monsters: caravan guard (fights, `side = "caravan"`), wagon (high HP, no attacks, moves
  only with its escort), the ambushers (`side = "hostile"`), Imperial soldiers
  (`side = "imperial"`).
- Rooms: the gate, the road, the outpost, the encampment, the lair rooms.
- Two shop records for the market, with no fixed stock.
- `[[event]] western_caravan`, every 2 hours.

### Script sketch

Illustrative only; the API names are proposals.

```lua
-- content/scripts/caravan.lua
local ROUTE   = route("outpost_square", "silvermere_square")   -- room names from content
local LAIRS   = { "road_3", "road_7", "old_bridge", "wolf_hollow", "west_gate_approach" }
local AMBUSH  = { -- by guards already dead
  [0] = { "bandit", "bandit" },
  [1] = { "bandit", "bandit", "bandit_archer" },
  [2] = { "bandit", "bandit_archer", "bandit_captain" },
  [3] = { "bandit_captain", "bandit_archer", "bandit_archer", "bandit" },
}

function start()
  if state.world.caravan_running then return end
  local c = spawn_group("outpost_square", {
    leader = "wagon", followers = { "wagon", "caravan_guard", "caravan_guard", "caravan_guard" },
  })
  state.world.caravan = { group = c.id, dead_guards = 0 }
  state.world.caravan_running = true
  room_say("outpost_square", "A merchant caravan forms up and rolls toward the western road.")
  c:walk_route(ROUTE, { pace = "20s", on_arrive = "caravan.arrived_room" })
end

function arrived_room(c, room)
  if contains(LAIRS, room.name) and rng(100) <= 70 then
    local wave = AMBUSH[math.min(state.world.caravan.dead_guards, 3)]
    local foes = spawn_here(room, wave, { side = "hostile", target_side = "caravan" })
    c:halt_until_clear(room, { unwatched = "resolve", kill_chance = 65 })
  end
  if room.name == "silvermere_square" then market_open(c) end
end

function guard_died(guard, killer)
  local s = state.world.caravan
  s.dead_guards = s.dead_guards + 1
  if s.dead_guards >= 3 then
    room_say(guard.room, "With the last guard down, the wagons are overrun.")
    caravan_lost()
  end
end

function market_open(c)
  open_shop("silvermere_square", "caravan_market", random_stock("caravan_goods", 12))
  open_shop("silvermere_park", "caravan_curios", random_stock("caravan_curios", 8))
  room_say("silvermere_square", "The caravan's merchants throw open their wagons.")
  after("45m", "caravan.market_close")
end

function market_close()
  close_shop("silvermere_square"); close_shop("silvermere_park")
  local c = group(state.world.caravan.group)
  c:walk_route(route("silvermere_square", "khazarad_gate"), { pace = "20s",
    on_arrive = "caravan.arrived_room", on_done = "caravan.finish" })
end
```

### Balancing it

- With **resolved** unwatched fights, the 65% target is exact, and the escalation is the
  `AMBUSH` table plus `kill_chance`.
- With **full** fights, a headless run of the scenario (the testkit with a seeded RNG)
  run a few thousand times gives the real survival odds to tune against.
- Either way, tuning is editing the script and the content, not recompiling.

## Processing cost

Rough orders of magnitude, not measurements. A modern core runs tens to hundreds of
millions of simple Lua instructions a second; a small Lua call costs well under a
microsecond to a few microseconds.

| Part of the caravan | How often | Work |
|---|---|---|
| spawn | every 2 hours | one event call |
| walking | a step every 10-30 s, ~40 rooms | one small call a step |
| an ambush fought blow by blow | a round every 5 s | ~10 combatants × a few blows; even with every blow scripted at ~5,000 instructions, ~150,000 instructions a round: about a millisecond every 5 s |
| market | twice per visit | a few event calls |

A dozen scenarios like this at once, plus scripted weapons for a couple of hundred
players, stays within a few percent of one core. Memory: the VM's few megabytes plus
kilobytes of state per scenario. The budgets in [Hooks and tiers](#hooks-and-tiers) are
there to catch mistakes, not because the steady load is heavy.

## Order of work

| Step | What | Depends on |
|---|---|---|
| 1 | **Spike:** the crate, one VM, the scoped borrow, one hook (a command), the RNG swap, the instruction budget; builds on Windows and in Docker | none |
| 2 | **Core API and events:** player, room, item handles; enter/leave, use, death, timer hooks; script state table; `content check`; profiling counters and the circuit breaker | 1 |
| 3 | **Combat hooks:** blow and action tiers; rewrite one fork mechanic (the Gavel's burn) as a script to prove it | 2 |
| 4 | **Sides and combat away from players** | 2, [content monsters](content-monsters-spells.md#order-of-work) |
| 5 | **Routes, temporary shops, players and sides** | 4 |
| 6 | **The western caravan**, as the first scenario | 5, plus the area's rooms |
| 7 | **Polish:** reload command, the API reference in `docs/`, the `lua` clause in stock-style scripts | 2 |

## Risks

- **Two ways to build a feature.** Rust fork abilities and Lua scripts side by side. The
  [rule above](#rust-or-lua-the-rule) has to be applied consistently, or behaviour ends
  up in whichever was handy.
- **Combat away from players** touches the energy round, the most sensitive code in the
  engine. Stock behaviour must not change when no monster has a side: the new loop only
  picks up rooms with opposing sides.
- **API growth.** Every API call is a promise. Start small, grow it from real scripts,
  and version it.
- **MegaMud.** New lines from scripts (caravan arrivals, ambush text) need checking
  against MegaMud like any fork text.
- **Balance sim.** Rules in Rust stay testable in Rust. Content scripts that change
  combat (weapon procs) need the sim to load the script runtime to stay accurate.

## Decisions

1. Lua, embedded through `mlua`, one VM on the engine thread.
2. Hooks set the tier; tiers set budgets and the API allowed.
3. Budgets count instructions; a wall-clock limit backs them up.
4. Scripts attach to records and events; nothing runs globally per attack.
5. A script that keeps blowing its budget is switched off, not left to stall the game.
6. Engine-wide rules stay in Rust; content behaviour goes in Lua, at any frequency.

## Open questions

1. **Lua 5.4 or Luau.** Luau has the sandbox and interrupt built in and gradual typing;
   Lua 5.4 is the one builders know.
2. **Budget numbers.** The tier budgets are placeholders until profiling exists.
3. **Unwatched fights.** Default to resolved or full when a scenario doesn't say.
4. **Script errors players see.** Proposed: none; the hook falls back to stock behaviour
   and sysops get the error.
5. **Who may reload scripts live.** Proposed: sysops only, through the admin API.
