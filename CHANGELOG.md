# Changelog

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
