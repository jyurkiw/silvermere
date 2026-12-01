# Content: new monsters and spells, and stock changes

Status: **design, not started.** Grows the content overlay
([content-overlay.md](content-overlay.md)) so `content/` can define real monsters and
spells, and change the stock records the fork needs to touch. Fork-only.

- [Why](#why)
- [What content can do today](#what-content-can-do-today)
- [Principles](#principles)
- [Monsters](#monsters)
- [Spells](#spells)
- [Stock changes](#stock-changes)
- [Install order and reinstalls](#install-order-and-reinstalls)
- [Order of work](#order-of-work)
- [What content still can't do](#what-content-still-cant-do)
- [Decisions](#decisions)
- [Open questions](#open-questions)

## Why

Fork designs keep needing things the overlay can't express:

| Need | Design | Blocked by |
|---|---|---|
| A boss and a prize for Mjolnir's quest | [Armsman.md](Armsman.md#limited-throwing-weapons) | new monsters are NPC copies; no items placed in rooms |
| The Incineration Gavel in the chest tables | [Armsman.md](Armsman.md#incineration-gavel) | no changes to stock text blocks |
| Mjolnir limit 1, the Gavel limit 2, weapon weights | [Armsman.md](Armsman.md#limited-throwing-weapons) | no `limit` or `weight` on new items |
| The Armsman as the new 100% experience baseline, the Warrior retired | [armsman-plan.md](armsman-plan.md#decisions) | `class_change` adds abilities only |
| Battle-mage spells for War Mages and Warlocks | [spells.md](spells.md) | no new spells |
| Retuning stock items (the throwing hammers) | [Armsman.md](Armsman.md#throwing-weapons) | `item_change` adds abilities only |

## What content can do today

| File | Adds | Changes stock |
|---|---|---|
| `classes.toml` | classes with titles | `[[class_change]]`: add or set abilities |
| `help.toml` | HELP topics (same words replace a stock topic) | - |
| `pets.toml` | pet kinds | - |
| `world.toml` | rooms, monsters, shops, items, text blocks, messages | `[[room_change]]`: add exits, set shop, NPC and script. `[[item_change]]`: add or set abilities |

A new record copies a stock one (`like`) and overrides what it names. Numbers sit in the
fork's ranges: rooms, monsters and items from 9000, shops from 900, text blocks and
messages from 20000 (`crates/silvermere-content/src/world.rs`).

New monsters override only name, description, talk block and carried items; level, HP,
attacks, spells and experience all come from the template. There are no spells, races or
actions in content at all.

## Principles

- **Keep the `like` pattern.** Every new field is optional and overrides the copied
  record. A short entry stays short, and an entry can start as a copy and grow.
- **Data only.** Content recombines what the engine already does. A new mechanic still
  needs a fork ability and code first (see [What content still can't
  do](#what-content-still-cant-do)).
- **Stock stays importable.** Stock changes are recorded so a re-import restores stock and
  the next install applies them again, as `class_change` does.
- **One shape with the world editor.** The compiler in [world-editor.md](world-editor.md)
  plans to write `[[monster_change]]`, `[[spell_change]]` and the like; the TOML here is
  the shape it writes.
- **Names, not codes.** Enums by their names from `silvermere-types/src/names.rs`
  (`MONSTER_TYPES`, `ALIGNMENTS`, `SPELL_TYPES`, `SPELL_TARGETS`, `RESIST_TYPES`,
  `MAGERY_TYPES`, ...), abilities by name as today.

## Monsters

### The record

`[[monster]]` grows optional fields covering the rest of the monster record
(`KnownMonster` in `silvermere-types/src/records/monster.rs`):

```toml
[[monster]]
number   = 9100
like     = 851                # colossal midnight dragon
name     = "storm giant jarl"
desc     = ["..."]
level    = 55
genindex = 55                 # spawn level band
group    = 12                 # monster group
hp       = 2400
hp_regen = 40
ac       = 90
dr       = 25
magic_res = 80
backstab_defence = 30
energy   = 1000
exp      = 25000              # per kill, before the level multiplier
alignment = "Evil"
undead   = false
gender   = "He"
weapon   = 0                  # item it wields, 0 none
worn     = 0
cash     = { gold = 200, platinum = 5 }
follow   = "Solo"             # group role
max_alive = 1
respawn_hours = 24
arrive_msg = 20100            # messages, stock or content
death_msg  = 20101
death_spell = 0
create_spell = 0
abilities = [{ name = "ResistLightning", value = 100 }]
items = [{ item = 9200, pct = 100, uses = -1 }]   # drops, as today

[[monster.attack]]            # up to 5; replaces all the template's attacks when any is given
kind     = "Normal"           # monster attack type, by name
accuracy = 80
pct      = 60                 # chance this attack is chosen
damage   = "20-45"
energy   = 400
hit_msg  = 20102
dodge_msg = 20103
miss_msg = 20104
hit_spell = 0

[[monster.spell]]             # up to 5; replaces all the template's spells when any is given
spell = 9300
pct   = 15
level = 50
```

### Checks

- Enum names known; values in range; attack percentages add to 100 or less; at most 5
  attacks, 5 spells, 10 items, 10 abilities.
- Every referenced item, message, spell and text block exists, in stock or in the same
  content.
- A `max_alive` of 1 with `respawn_hours` makes a boss; warn when a boss has no room that
  spawns it.

### Placing monsters

New rooms already spawn monsters (`gen_monster`, `mon_group`, `specmon`). Stock rooms
can't: `[[room_change]]` gains `gen_monster`, `mon_group`, `min_level`, `max_level` and
`max_monsters`.

### Items in rooms

A quest needs things lying in rooms. `[[room]]` and `[[room_change]]` gain `items`
(placed items, visible or hidden), written to `room_placed_items`.

### Live monsters on reinstall

The install already starts a new copy with none alive. When a monster's stats change
between installs, the live ones keep their old values and new spawns get the new ones
(simplest, and what a respawn does anyway). See [Open questions](#open-questions).

### Tests

A fixture monster that spawns in a room, fights with its own attacks, casts its spell and
drops its item; a second install changes nothing; a bad reference is refused; a boss
respawns after its hours.

## Spells

### The record

A new `[[spell]]` kind, with `like`, over the spell record (`Spell` in
`silvermere-types/src/records/spell.rs`). Numbers from a fork range, **2000** and up
(stock's last is 1398).

```toml
[[spell]]
number  = 2000
like    = 35                  # poison bolt
name    = "arc strike"
short   = "arcs"              # the word players type: unique across stock and content
desc    = ["...", "..."]
magery  = "Mage"
magery_level = 3
level   = 20                  # the level needed to cast
mana    = 12
energy  = 500
difficulty = 10
damage  = "12-28"             # minval-maxval
growth  = { min = [1, 4], max = [2, 4] }   # +1 min every 4 levels, +2 max every 4 levels
duration = 0
duration_growth = [0, 0]
level_cap = 0
type    = "Auto-Combat"
target  = "Monster"
element = "Lightening"        # the stock word, sic
resist  = { mode = "Always", stat = "Intellect", value = 0 }
flags   = []
abilities = [{ name = "Damage", value = 0 }]
message = 20200               # the cast's message, a content [[message]]
```

### Checks

- **Short names unique** across stock and content, or the CAST word becomes ambiguous.
- Enum names known; values in range.
- **Ability combinations.** `crates/silvermere-rules/src/spells/census.md` maps every
  ability to what each casting path does with it. A spell that mixes abilities in a way
  no stock spell does may reach paths that are faithful to the original but strange.
  Warn when a spell's abilities aren't in the census for its target and type; refuse
  abilities the census lists as unused for that path.

### How players and monsters get a spell

| Route | Today |
|---|---|
| A scroll | works already: a new item `like` a stock scroll with `abilities = [{ name = "LinkSpell", value = 2000 }]` |
| A spell shop | works already: a new shop listing the scroll |
| A script | works already: `learnspell 2000` in a text block |
| A class | the spell's `magery`, `magery_level` and `level` decide who may learn it, as stock |
| A monster | the monster's `[[monster.spell]]` list (above) |
| A weapon proc | `OneTimeCast` and `AutoUse` abilities on the item, as the Black Steel Chakram does |

### Tests

A fixture spell cast by a player and by a monster; learnt from a scroll and from a
script; a short-name clash refused; the spell list shows it at its level; a census
warning for an odd ability mix.

## Stock changes

Each change names a stock record by number and holds only what changes. The install
records each change (kind, number, a hash of the stock record it changed), like
`class_change` today.

| Kind | Changes | Needed for |
|---|---|---|
| `[[text_change]]` | a stock text block's text, whole | the Gavel in chest tables; quest hooks in stock rooms |
| `[[class_change]]` grown | HP, experience, fighting, weapons, armour, magic; `hidden = true` keeps it out of character creation | the experience rebalance; retiring the Warrior |
| `[[item_change]]` grown | every `[[item]]` override field, plus `remove_abilities` | retuning stock items |
| `[[monster_change]]` | every `[[monster]]` field | boss tweaks, stock drops |
| `[[spell_change]]` | every `[[spell]]` field | stock spell tweaks |
| `[[shop_change]]` | stock list, quantities, restock | stock shops selling fork items without copying the shop |
| `[[room_change]]` grown | spawn fields, placed items (above) | monsters and quests in stock areas |

**Drift guard.** A change keeps the hash of the stock record it was written against. If
a re-import brings a different stock record, the install warns, so the fork's copy never
silently replaces a changed stock record.

New items also gain `limit`, `weight`, `item_type`, `ac`, `dr`, `armour_type`, `worn`
and `charges`, so new armour and limited weapons don't depend on a template's values.

## Install order and reinstalls

Each kind installs after the kinds it can point at:

1. messages
2. text blocks (and `text_change`)
3. spells (and `spell_change`)
4. items (and `item_change`)
5. monsters (and `monster_change`)
6. shops (and `shop_change`)
7. rooms (and `room_change`), placed items
8. classes (and `class_change`)

Reinstalls stay idempotent: the same content gives the same rows. A record that content
no longer lists is warned about, not deleted, as today.

## Order of work

| Step | What | Size |
|---|---|---|
| 1 | Stock-change groundwork: change records with stock hashes, `[[text_change]]` | small |
| 2 | Grown `class_change` and `item_change`, new item fields (`limit`, `weight`, armour) | small-medium |
| 3 | Monsters: the record, attacks, spells, checks, spawn fields on `room_change`, placed items | medium |
| 4 | `[[monster_change]]`, `[[shop_change]]` | small |
| 5 | Spells: the record, checks, census warnings | medium-large |
| 6 | `[[spell_change]]` | small |
| 7 | `content-overlay.md` and `docs/` brought up to date; the world editor's compiler pointed at the same shapes | small |

Steps 1 and 2 unblock the Armsman work (the Gavel, limits, the experience rebalance).
Step 3 unblocks Mjolnir's quest; it can use stock spells until step 5.

## What content still can't do

Content recombines stock mechanics. These still need a fork ability and engine code
first, or a Lua script once [lua-scripting.md](lua-scripting.md) is built, then content
can use them:

- a spell effect no stock ability gives (the Gavel's fire burn, as designed, isn't the
  stock poison rule);
- a monster behaviour no stock monster has;
- Mjolnir's area stun on THROW.

Races and actions (socials) stay out of scope until something needs them.

## Decisions

1. New monsters and spells keep the `like` pattern; every field optional.
2. Stock changes are recorded with a hash of the stock record, and an install warns when
   stock has changed under them.
3. Fork spells are numbered from 2000.
4. Giving a monster any attack (or spell) replaces all of its template's attacks (or
   spells).

## Open questions

1. **Live monsters on reinstall.** Keep the old stats until they respawn (proposed), or
   update the live ones.
2. **Census checks: warn or refuse?** Proposed: warn on unfamiliar mixes, refuse only what
   the census marks unused for that path.
3. **Hiding a stock class.** `hidden = true` keeps it out of character creation; what
   happens to existing characters of that class (proposed: nothing, they keep playing).
4. **Races and actions.** Out of scope until a design needs them.
