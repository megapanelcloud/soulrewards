# Configuration

`plugins/soulrewards/config.yml` is written on the first start. After a change run
`/reward reload`. A value that cannot be used is named in the server log and replaced by its
default. A file that is no YAML at all is left untouched: a reload keeps the previous settings,
and at a server start every reward is off until the file is fixed and reloaded.

## General settings

| Key | Default | Meaning |
|---|---|---|
| `config-version` | `2` | Format of the file. Leave it |
| `language` | `auto` | `auto`: every player reads the language of its client. A code such as `en_us` or `de_de`: that one for everyone, see [Languages](#languages) |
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
| `cooldown-hours` | Wait between two claims (at least 1). A shorter value also cuts running waits |
| `available-on-first-join` | `false`: a new player first waits a whole cooldown |
| `slot` | Slot in the menu, 0 to 35, not 4. The three must differ |
| `icon`, `claimed-icon` | Item ids for the menu |
| `description` | Own lines for the menu. Empty: built from the reward lines |
| `description_de` | The same for German readers; also `description_<language>` for others. Without it they read `description` |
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

`[message]`, `[actionbar]`, `[title]` and `[subtitle]` can be written for one language, given
by its two or three letters. Where a reward has such lines for the reader's language, they take
the place of the untagged lines of the same type:

```yaml
- "[title] <gold>Bonus week"
- "[title:de] <gold>Bonuswoche"
```

The English text lines of the default config follow the reader's language by themselves as long
as they are left as they are; a changed line is shown to everyone who has no line of its own.

Texts use [MiniMessage](https://docs.advntr.dev/minimessage/format.html) and may hold
placeholders of other plugins. Their values are shown as written (no tags or colour codes) and
shortened to 256 characters.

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

## Languages

With `language: auto` every player reads menus and messages in the language of its client: German
for a German client (also Austrian and Swiss), English for all others. A change in the client's
options counts from the next message or menu. Messages to everyone come in the language of each
reader. Item names are translated by the client itself.

A file of `config-version: 1` with `language: en_us`, the old default, is read as `auto`. To keep English
for everyone, set `config-version: 2` and `language: en_us`. Any other language set in an older
file stays.

`lang/en_us.yml` and `lang/de_de.yml` hold every text in MiniMessage. Edit a text there to change
it for one language, or add a file such as `fr_fr.yml` for another one; a text it does not have is
English. A text you delete falls back to the built-in one.

- The server console and its log get English, or the language set in `config.yml`.
- A player who was online while the plugin was reloaded (`/reload` or disabling and enabling it)
  reads English until joining again. `/reward reload` keeps the languages.
- Your own reward names go into `reward-daily`, `reward-weekly` and `reward-monthly` of each
  language file.

## What happens when something goes wrong

A claim is checked and recorded in the player's data before anything is given, so it cannot be
made twice. What could not be handed out yet stays in that record and arrives at the next join,
respawn, `/rewards` or `/reward claim`.

| Reward | After a server crash right after a claim |
|---|---|
| Items, levels, money of SoulBasics | Saved together with the record: exactly once, or the claim is undone and can be made again |
| Commands, money of another economy | Never twice. They run once the record without them is on disk; a crash in the moment between the two loses them. That is about one tick (0.05 s), measured up to 0.1 s when 20 players collect at once, and up to about 1 s when each of them has about 1 MB of player data |

While the player's data cannot be written (full disk, missing permission), commands and money of
another economy are not started. They wait in the record, and the server log says so.

Player files are read in the background. A file that takes more than 3 s to read is named in the
server log: only the commands and money of that player wait for it, everyone else's go on, unless
12 or more files hang at the same time. If the server crashes while such a file hangs, that
player's commands and money of another economy can be lost.

A claim's wait is stored as a point in time, so time zones and summer time do not move it. A
server clock that was turned back makes waits longer, but never longer than one `cooldown-hours`
from now: the next time the player joins or opens the rewards, a longer wait is cut to that. This
also ends locks left by a clock that ran ahead. The cut is saved, so a player who visits while
the clock is far behind gets the reward that much earlier once the clock is right again. Nothing
is cut while `cooldown-hours` cannot be read; `/reward reset` ends a wait at once.

The record lives in the player's data file of the world. Deleting that file opens the rewards
for that player again. `/reward reset` notes are kept in `plugins/soulrewards/resets.txt`; lines
in it that cannot be read are named in the server log, and the old file is kept as a `.bak` copy.
