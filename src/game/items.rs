//! Item stacks: the rewards, their names and the player's room for them.

use std::collections::HashMap;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid, World};

use crate::logic::action::Action;
use crate::logic::reward::ALL;
use crate::logic::text::{title_case, translation_key};
use crate::logic::{claim, room};
use crate::state::Catalog;

/// The slots of the main inventory.
const SLOTS: u32 = 36;

/// What the menu and the room check need to know of an item; looked up once per load.
#[derive(Clone, Debug)]
pub struct ItemFacts {
    /// How many one slot holds.
    pub stack: u32,
    /// Its name as markup that each client reads in its own language.
    pub name: String,
}

/// An error for an id the server does not know.
pub fn facts(id: &str) -> Result<ItemFacts> {
    let stack = ItemStack::of(id, 1).map_err(|e| Error::msg(format!("item {id}: {e}")))?;
    let most = stack.component("minecraft:max_stack_size").ok();
    let most = most.and_then(|s| s.trim().parse().ok()).unwrap_or(64).clamp(1, 99);
    let fallback = title_case(id);
    let name = match stack.component("minecraft:item_name").ok().as_deref().and_then(translation_key) {
        Some(key) => format!("<lang_or:{key}:'{fallback}'>"),
        None => fallback,
    };
    Ok(ItemFacts { stack: most, name })
}

/// How many of an item one slot holds. An error for an id the server does not know.
pub fn most_per_stack(id: &str) -> Result<u32> {
    facts(id).map(|facts| facts.stack)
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

/// The slots these items fill. Items of the config are known already.
pub fn slots_needed(catalog: &Catalog, items: &[(String, u32)]) -> Result<u32> {
    let sized = items
        .iter()
        .map(|(id, count)| {
            let known = catalog.items.get(id).map(|facts| facts.stack);
            Ok((*count, known.map_or_else(|| most_per_stack(id), Ok)?))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(room::slots_needed(&sized))
}

/// Takes out what this server does not know, so that one typo never breaks the menu, and
/// looks up the rest.
pub fn check(catalog: &mut Catalog, problems: &mut Vec<String>) {
    let mut known = HashMap::new();
    let mut find = |id: &str| {
        if !known.contains_key(id)
            && let Ok(facts) = facts(id)
        {
            known.insert(id.to_owned(), facts);
        }
        known.contains_key(id)
    };
    for (reward, def) in ALL.into_iter().zip(catalog.settings.rewards.iter_mut()) {
        for (icon, fallback) in
            [(&mut def.icon, "minecraft:chest_minecart"), (&mut def.claimed_icon, "minecraft:minecart")]
        {
            if !find(icon) {
                // Empty only while `config.yml` is unreadable, which is reported already.
                if !icon.is_empty() {
                    problems.push(format!("config.yml: {}: there is no item {icon}", reward.id()));
                }
                fallback.clone_into(icon);
            }
        }
        for lines in [&mut def.actions, &mut def.premium] {
            lines.retain(|line| {
                let Action::Item(id, _) = line else {
                    return true;
                };
                let ok = find(id);
                if !ok {
                    problems
                        .push(format!("config.yml: {}: there is no item {id}, line left out", reward.id()));
                }
                ok
            });
        }
        def.enabled &= !def.actions.is_empty();
    }
    catalog.items = known;
    warn_too_big(catalog, problems);
    for name in &catalog.settings.disabled_worlds {
        if World::find(name).is_err() {
            problems.push(format!("config.yml: disabled-worlds: there is no world {name}"));
        }
    }
}

/// A reward that never fits into an inventory is refused to everyone.
fn warn_too_big(catalog: &Catalog, problems: &mut Vec<String>) {
    for reward in ALL {
        let def = catalog.settings.reward(reward);
        for (key, lines) in [("rewards", &def.actions), ("premium-rewards", &def.premium)] {
            let needed = slots_needed(catalog, &claim::plan(lines, &[]).items).unwrap_or(0);
            if def.enabled && needed > SLOTS {
                problems.push(format!(
                    "config.yml: {}.{key} needs {needed} inventory slots, a player has {SLOTS}: \
                     with check-free-slots nobody can collect it",
                    reward.id()
                ));
            }
        }
    }
}
