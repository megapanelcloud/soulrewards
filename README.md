# SoulRewards

Daily, weekly and monthly rewards that players collect from a menu, for
[Soulshale](https://soulshale.org) servers. It is a native plugin written in Rust, and a port of
the idea and feature set of [DailyRewards](https://github.com/Revivalo/DailyRewards) by Revivalo
(MIT).

**Version 0.1.4**, built against Soulshale `0.1.0-beta.39` for Minecraft `26.4.1` (plugin API
`1.0`).

<img src="docs/images/icon.png" width="96" alt="MegaPanel logo">

![A weekly reward title after a claim, with the items in the hotbar](docs/images/claim.png)

*Collecting the weekly reward.*

> [!TIP]
> **Need a Minecraft server?** Host your Soulshale server at [MegaPanel](https://megapanel.cloud/): free Soulshale package, plugins, console and backups in one panel.

| Rewards ready | Daily reward collected | Settings |
|---|---|---|
| ![The rewards menu](docs/images/menu-ready.png) | ![The menu after a claim](docs/images/menu.png) | ![The two settings](docs/images/settings.png) |

![Reminder, announcements and help in chat](docs/images/chat.png)

*Reminder, announcements and the help.*

## Features

- Three rewards with their own cooldowns, icons and contents, and a live countdown in the menu.
- Premium contents for players with a permission.
- Rewards as items, money, experience levels, commands, messages, titles, sounds and fireworks.
- A reminder on join, or collecting on join; every player chooses for themselves.
- Required play time that slows down fresh accounts, and worlds without claims. The time is
  reached once and idle time counts: put valuable rewards behind a permission.
- Every claim counts once, however it is made. What does not fit or cannot be paid yet waits;
  [the configuration](docs/CONFIGURATION.md#what-happens-when-something-goes-wrong) says what a
  server crash can do. Commands and money of other economies usually follow within a tick of the
  save, also when many players collect at once.
- Works on its own; money rewards need an economy such as SoulBasics.
- English and German texts, all editable: every player reads the language of its Minecraft
  client, and reward texts of your own can be written in both.

## Installation

1. Put `soulrewards-<version>.soul` (Linux x86_64) into the server's `plugins/` folder.
2. Start the server. `plugins/soulrewards/` then has `config.yml` and `lang/`.
3. Players type `/rewards`.

A new player collects the daily reward after 30 minutes of play; the weekly and monthly rewards
open after their first cooldown. All of that can be changed in
[the configuration](docs/CONFIGURATION.md).

Optional: an economy such as SoulBasics for `[money]` rewards, a permission plugin such as
`soulshale-perms` for premium rewards, and
[soulshale-placeholders](https://github.com/MobilGame06/soulshale-placeholders).

## Commands and permissions

`/rws` works like `/rewards`, `/rw` like `/reward`.

| Command | Permission | Default | What it does |
|---|---|---|---|
| `/rewards` | `soulrewards.use` | everyone | The rewards menu |
| `/reward claim <daily\|weekly\|monthly\|all>` | `soulrewards.use` | everyone | Collects without the menu |
| `/reward claim <reward> <player>` | `soulrewards.claim.others` | operators | Collects for an online player |
| `/reward settings` | `soulrewards.settings` | everyone | Reminder and collecting on join |
| `/reward toggle <joinNotification\|autoClaim>` | `soulrewards.settings` | everyone | Switches one of the two |
| `/reward help` | `soulrewards.help` | everyone | The commands you may use |
| `/reward reset <player> <daily\|weekly\|monthly\|all>` | `soulrewards.reset` | operators | Opens a reward again, also for offline players |
| `/reward reload` | `soulrewards.reload` | operators | Reads the files again |

| Permission | Default | What it allows |
|---|---|---|
| `soulrewards.daily`, `.weekly`, `.monthly` | everyone | Claiming that reward |
| `soulrewards.daily.premium`, `.weekly.premium`, `.monthly.premium` | nobody | The premium contents |
| `soulrewards.settings.joinnotification` | everyone | The reminder on join |
| `soulrewards.settings.autoclaim` | everyone | Collecting on join |
| `soulrewards.bypass.playtime` | nobody | Claiming without the required play time |
| `soulrewards.bypass.freeslots` | nobody | Claiming with a full inventory; the items wait |
| `soulrewards.bypass.disabledworlds` | nobody | Claiming in disabled worlds |

## Placeholders

With [soulshale-placeholders](https://github.com/MobilGame06/soulshale-placeholders), or in any
plugin that uses Soulshale's placeholder service. They answer for online players. A cooldown reads
`Available` when the reward is open and `-` when it is not permitted.

| Placeholder | Value | Example |
|---|---|---|
| `%soulrewards_available%` | Rewards that are off cooldown and permitted (play time, world and inventory are not counted) | `2` |
| `%soulrewards_cooldown_daily%` | Time until the daily reward | `23h 59m` |
| `%soulrewards_cooldown_weekly%` | Time until the weekly reward | `6d 23h` |
| `%soulrewards_cooldown_monthly%` | Time until the monthly reward | `29d 23h` |

## Coming from DailyRewards

The files of DailyRewards are not read, and claims made there are not imported.

- Left out: MySQL, MariaDB, PostgreSQL and SQLite storage, data import, the update checker,
  statistics, the AuthMe, ItemsAdder and Oraxen hooks, custom heads and model data, the developer
  API and the menu size.
- Two languages instead of thirteen, chosen per player; more can be added.
- Permissions are called `soulrewards.…` instead of `dailyreward.…`. `dailyreward.manage` is now
  `soulrewards.reset`, the three bypass permissions are `soulrewards.bypass.…`, and there is no
  `dailyreward.admin` that grants everything.
- Placeholders are called `%soulrewards_…%` instead of `%dailyrewards_…%`, and their time format
  is fixed.
- There are no `/dailyreward`, `/dailyrewards`, `/dreward` or `/drewards` commands.
- Placeholders of other plugins are not filled into reward commands, so that no text a player can
  change ends up in one.
- One sound for every claim instead of one per reward, and one menu slot per reward.
- Claiming is open to everyone by default; in DailyRewards it needs a permission.
- The required play time is 30 minutes instead of 100, and the daily reward is open on the first
  join.
- The menu describes a reward from its lines. New lines: `[item]`, `[money]` and `[levels]`.

## Building

With Rust (the version is in `rust-toolchain.toml`):

```sh
cargo test
scripts/package.sh   # writes dist/soulrewards-<version>.soul
```

## Licence

MIT, see [LICENSE](LICENSE). The idea, the features and the command names are from DailyRewards
by Revivalo, see [NOTICE](NOTICE). Licences of the libraries in the binary are in
[THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES). The MegaPanel name and logo are not covered by the
MIT license.

---
Made by [MegaPanel](https://megapanel.cloud/) · Host your Soulshale server now at [megapanel.cloud](https://megapanel.cloud/)

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
