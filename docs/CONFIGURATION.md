# Configuration

`plugins/soulrewards/config.yml` is written on the first start. After a change run
`/reward reload`. A value that cannot be used is named in the server log and replaced by its
default. A file that is no YAML at all is left untouched: a reload keeps the previous settings,
and at a server start every reward is off until the file is fixed and reloaded.

## General settings

| Key | Default | Meaning |
|---|---|---|
| `config-version` | `1` | Format of the file. Leave it |
| `language` | `en_us` | `en_us` or `de_de`, one language for the whole server |
| `required-play-minutes` | `30` | Play time on this server before any claim; `0` switches it off. It is reached once per account and idle time counts, so it slows down fresh accounts but does not stop them |
| `check-free-slots` | `true` | Refuse a claim whose items do not fit. With `false` the rest waits until there is room |
| `disabled-worlds` | `[]` | Worlds without claims and reminders, e.g. `minecraft:the_nether` |
| `announce` | `true` | Tell the other players about a claim from the menu or a command. Players who cannot see the claimer are not told |
| `keep-menu-open` | `true` | Keep the menu open after a claim |
| `settings-button` | `true` | Show the settings button in the menu |
| `join.delay-seconds` | `3` | Time after joining before the reminder or the automatic claim |
| `join.notify-by-default` | `true` | Remind players who never chose |
| `join.auto-claim-by-default` | `false` | Collect on join for players who never chose |
| `sounds.menu-open`, `.claim`, `.unavailable`, `.reminder` | | Sound ids; empty switches one off |

## Rewards

There are three: `rewards.daily`, `rewards.weekly` and `rewards.monthly`.

| Key | Meaning |
|---|---|
| `enabled` | Switches the reward off and on. Missing means on; a value other than `true` or `false` (also `yes`/`no`, `on`/`off`) switches it off and is named in the server log |
| `cooldown-hours` | Wait between two claims (at least 1) |
| `available-on-first-join` | `false`: a new player first waits a whole cooldown |
| `slot` | Slot in the menu, 0 to 35, not 4. The three must differ |
| `icon`, `claimed-icon` | Item ids for the menu |
| `description` | Own lines for the menu. Empty: built from the reward lines |
| `rewards` | What a claim gives |
| `premium-rewards` | Given instead with `soulrewards.<reward>.premium`. Empty: the same as `rewards` |

## Reward lines

| Line | What it does |
|---|---|
| `[item] <item id> <count>` | Items into the inventory, e.g. `[item] minecraft:diamond 2`. Plain items only; use a command for items with components |
| `[money] <amount>` | Money through the economy, e.g. `[money] 250.50` |
| `[levels] <levels>` | Experience levels |
| `[console] <command>` | A command run by the console |
| `[player] <command>` | A command run as the player, with the player's permissions |
| `[message] <text>` | A chat message; `\|` starts a new line |
| `[actionbar] <text>` | A text above the hotbar |
| `[title] <text>`, `[subtitle] <text>` | A title on the screen |
| `[sound] <sound id>` | A sound for the player |
| `[firework] type:ball_large, colors:{FF8800;FFDD00}, power:1` | A firework at the player; it hurts nobody. Left out while someone online cannot see the player |

Texts use [MiniMessage](https://docs.advntr.dev/minimessage/format.html) and may hold
placeholders of other plugins.

In lines, `%player%` is the player's name, `%uuid%` the UUID and `%type%` the reward (`daily`,
`weekly`, `monthly`). Placeholders of other plugins are not filled into commands.

Vanilla commands that want a player, such as `give`, `experience` or `spawnpoint`, take no UUID.
Run them as the player instead, or use the name:

```yaml
- "[console] execute as %uuid% run give @s minecraft:diamond 2"
- "[console] experience add %player% 5 levels"
```

A claim with `%player%` in a command is refused for a name with anything but letters, digits and
`_`, so the name is safe there. A command that does nothing is named in the server log; the claim
counts all the same, so try new lines once.

A reward whose items need more than the 36 inventory slots is named in the server log: with
`check-free-slots` nobody could collect it.

## Texts

`lang/en_us.yml` and `lang/de_de.yml` hold every text in MiniMessage. A text you delete falls
back to the built-in one.

## What happens when something goes wrong

A claim is checked and recorded in the player's data before anything is given, so it cannot be
made twice. What could not be handed out yet stays in that record and arrives at the next join,
respawn, `/rewards` or `/reward claim`.

| Reward | After a server crash right after a claim |
|---|---|
| Items, levels, money of SoulBasics | Saved together with the record: exactly once, or the claim is undone and can be made again |
| Commands, money of another economy | Never twice. They run once the record without them is on disk; a crash in the moment between the two, about one tick, loses them |

While the player's data cannot be written (full disk, missing permission), commands and money of
another economy are not started. They wait in the record, and the server log says so.

A claim's wait is stored as a point in time, so time zones and summer time do not move it. A
server clock that was turned back only makes waits longer; `/reward reset` ends one.

The record lives in the player's data file of the world. Deleting that file opens the rewards
for that player again. `/reward reset` notes are kept in `plugins/soulrewards/resets.txt`; lines
in it that cannot be read are named in the server log, and the old file is kept as a `.bak` copy.
