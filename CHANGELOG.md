# Changelog

## 0.1.4

- Every player reads menus and messages in the language of its client: German for a German one,
  English for all others. The new default is `language: auto`.
- **Upgrading:** `language: en_us` in a file of `config-version: 1` was the default and now means
  `auto`. To keep English for everyone set `config-version: 2`. Other languages set there stay.
- Messages about other players' claims come in each reader's language.
- Reward texts in two languages: `description_de` and text lines such as `[title:de]`. The text
  lines of the default config follow the language by themselves while left as they are.
- Placeholders of other plugins are filled into the console's answers.

## 0.1.3

- Reward commands and money of another economy arrive sooner when many players collect at once:
  player files are read by threads of the plugin's own, one after the other without a pause.
- A player file that cannot be read no longer holds up the commands and money of everyone else.
  The server log names it after 3 s. This holds as long as fewer than 12 files hang at once.
- Two values of other plugins' placeholders right next to each other can no longer form
  formatting; backslashes at the end of a value are dropped.

## 0.1.2

- Values of other plugins' placeholders are shown as written and shortened to 256 characters,
  so that a nickname can no longer put clickable text into a broadcast, menu or message.
- Player files are read in the background while commands or money of another economy wait for
  the save.
- No wait is longer than one `cooldown-hours` from now, so that a server clock that ran ahead
  no longer locks rewards for long. A shortened cooldown therefore counts for running waits.
- "Your waiting reward has arrived" is only said once something has reached the player.
- A reward whose `enabled` cannot be read (such as `fasle`) is now off instead of on.
- When another economy refuses a payment, the player is told that the money waits.
- The plugin's own placeholders in reward messages show the state after the claim.
- Less tick time on clicks in the settings menu.

## 0.1.0

First version: daily, weekly and monthly rewards in a menu, premium rewards by permission, items,
money, experience levels, commands, messages, titles, sounds and fireworks as rewards, a reminder
or automatic collecting on join, required play time, disabled worlds, placeholders, English and
German texts. Claims are kept through server crashes, and fireworks and announcements leave out
those who cannot see the player.
