//! What a claim shows: messages, titles, sounds and fireworks. None of it is owed.

use soulshale_plugin::abi::players::sound_source;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{Key, Player, Uuid, Vec3};

use crate::lang::Lang;
use crate::logic::action::Action;
use crate::logic::localize::{for_reader, shipped_key};
use crate::logic::text::fill_percent;
use crate::placeholders::shown;
use crate::state::{Core, lock, now};

/// How long a firework of a reward is remembered as harmless.
const FIREWORK_MS: u64 = 30_000;

/// Plays a sound at the player, for it alone. An empty name is silence.
pub fn sound(ctx: &Ctx<'_>, player: Uuid, name: &str) {
    if name.is_empty() {
        return;
    }
    let played = ctx
        .entity(player)
        .location()
        .and_then(|at| Player::new(player).sound(name, sound_source::MASTER, at.pos, 0.8, 1.0));
    if let Err(e) = played {
        soulshale_plugin::debug!("no sound {name}: {e}");
    }
}

/// A text line of the config; one left as shipped comes in the reader's language.
fn markup(lang: &Lang, player: Uuid, text: &str, values: &[(&str, &str)]) -> Text {
    let translated = shipped_key(text).map(|key| lang.raw(key, &[]));
    Text::mini(&shown(Some(player), fill_percent(translated.as_deref().unwrap_or(text), values)))
}

/// Whether anyone online may not see the player, as with vanished staff.
fn hidden_from_someone(player: Uuid) -> bool {
    Player::online().map_or(true, |all| {
        all.iter().any(|viewer| {
            viewer.uuid().to_u128() != player.to_u128() && !viewer.can_see(player).unwrap_or(false)
        })
    })
}

fn firework(core: &Core, ctx: &Ctx<'_>, player: Uuid, nbt: &str) -> Result<()> {
    // A rocket shows everyone around where the player stands.
    if hidden_from_someone(player) {
        return Ok(());
    }
    let mut at = ctx.entity(player).location()?;
    at.pos = Vec3 { y: at.pos.y + 1.5, ..at.pos };
    let rocket = ctx.world(at.world).spawn(Key::of("minecraft:firework_rocket")?, at.pos, 0.0, 0.0, nbt)?;
    let mut fireworks = lock(&core.fireworks);
    fireworks.retain(|(_, until)| *until > now());
    fireworks.push((rocket.to_u128(), now() + FIREWORK_MS));
    Ok(())
}

fn show_one(
    core: &Core,
    ctx: &Ctx<'_>,
    player: Uuid,
    lang: &Lang,
    line: &Action,
    values: &[(&str, &str)],
    quiet: bool,
) -> Result<()> {
    let subject = Player::new(player);
    match line {
        Action::Message(text) => {
            text.split('|').try_for_each(|part| subject.send(markup(lang, player, part, values)))
        }
        Action::Actionbar(text) => subject.action_bar(markup(lang, player, text, values)),
        Action::Sound(name) if !quiet => {
            sound(ctx, player, name);
            Ok(())
        }
        Action::Firework(rocket) => firework(core, ctx, player, &rocket.nbt()),
        _ => Ok(()),
    }
}

/// Shows the lines of a claim. A line that fails does not keep the others from the player.
pub fn show(
    core: &Core,
    ctx: &Ctx<'_>,
    player: Uuid,
    lines: &[Action],
    values: &[(&str, &str)],
    quiet: bool,
) {
    let catalog = core.catalog();
    let lang = catalog.lang.of(Some(player));
    let mut title = None;
    let mut subtitle = None;
    for line in for_reader(lines, lang.family()) {
        match line {
            Action::Title(text) => title = Some(markup(lang, player, text, values)),
            Action::Subtitle(text) => subtitle = Some(markup(lang, player, text, values)),
            other => {
                if let Err(e) = show_one(core, ctx, player, lang, other, values, quiet) {
                    soulshale_plugin::warn!("a reward effect failed: {e}");
                }
            }
        }
    }
    if title.is_some() || subtitle.is_some() {
        let empty = || Text::mini("");
        let shown = Player::new(player).title(
            &title.unwrap_or_else(empty),
            &subtitle.unwrap_or_else(empty),
            5,
            40,
            10,
        );
        if let Err(e) = shown {
            soulshale_plugin::warn!("a reward title failed: {e}");
        }
    }
}
