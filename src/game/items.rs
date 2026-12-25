//! Item stacks: the rewards, their names and the player's room for them.

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid, World};

use crate::config::Settings;
use crate::logic::action::Action;
use crate::logic::reward::ALL;
use crate::logic::room;
use crate::logic::text::{title_case, translation_key};

/// How many of an item one slot holds. An error for an id the server does not know.
pub fn most_per_stack(id: &str) -> Result<u32> {
    let stack = ItemStack::of(id, 1).map_err(|e| Error::msg(format!("item {id}: {e}")))?;
    let set = stack.component("minecraft:max_stack_size").ok();
    Ok(set.and_then(|s| s.trim().parse().ok()).unwrap_or(64).clamp(1, 99))
}

/// The item's name as markup that each client reads in its own language.
#[must_use]
pub fn name(id: &str) -> String {
    let fallback = title_case(id);
    let component = ItemStack::of(id, 1).and_then(|s| s.component("minecraft:item_name"));
    match component.ok().as_deref().and_then(translation_key) {
        Some(key) => format!("<lang_or:{key}:'{fallback}'>"),
        None => fallback,
    }
}

/// The empty slots of the main inventory.
pub fn free_slots(ctx: &Ctx<'_>, player: Uuid) -> Result<u32> {
    let entity = ctx.entity(player);
    let mut free = 0;
    for slot in 0..36 {
        free += u32::from(entity.slot(&format!("container.{slot}"))?.is_empty());
    }
    Ok(free)
}

/// The slots these items need beyond the free ones; 0 when they fit.
pub fn slots_missing(ctx: &Ctx<'_>, player: Uuid, items: &[(String, u32)]) -> Result<u32> {
    if items.is_empty() {
        return Ok(0);
    }
    let sized =
        items.iter().map(|(id, count)| Ok((*count, most_per_stack(id)?))).collect::<Result<Vec<_>>>()?;
    Ok(room::slots_needed(&sized).saturating_sub(free_slots(ctx, player)?))
}

/// Takes out what this server does not know, so that one typo never breaks the menu.
pub fn check(settings: &mut Settings, problems: &mut Vec<String>) {
    let known = |id: &str| most_per_stack(id).is_ok();
    for (reward, def) in ALL.into_iter().zip(settings.rewards.iter_mut()) {
        for (icon, fallback) in
            [(&mut def.icon, "minecraft:chest_minecart"), (&mut def.claimed_icon, "minecraft:minecart")]
        {
            if !known(icon) {
                problems.push(format!("config.yml: {}: there is no item {icon}", reward.id()));
                fallback.clone_into(icon);
            }
        }
        for lines in [&mut def.actions, &mut def.premium] {
            lines.retain(|line| {
                let Action::Item(id, _) = line else {
                    return true;
                };
                let ok = known(id);
                if !ok {
                    problems
                        .push(format!("config.yml: {}: there is no item {id}, line left out", reward.id()));
                }
                ok
            });
        }
        def.enabled &= !def.actions.is_empty();
    }
    for name in &settings.disabled_worlds {
        if World::find(name).is_err() {
            problems.push(format!("config.yml: disabled-worlds: there is no world {name}"));
        }
    }
}
