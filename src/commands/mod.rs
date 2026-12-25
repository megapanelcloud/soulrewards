//! `/rewards` opens the menu, `/reward` does everything else.

use soulshale_plugin::prelude::*;
use soulshale_plugin::{
    ArgType, Command, Concurrent, Invocation, PermissionDefault, Player, Sender, SuggestRequest, Uuid,
};

use crate::SoulRewards;
use crate::logic::text::strip;
use crate::placeholders::shown;
use crate::state::Core;

mod admin;
mod player;

/// A node of a command tree of the plugin.
pub type Node = Command<SoulRewards, Concurrent>;

/// Permission nodes and who has them without a permission plugin.
const PERMISSIONS: [(&str, PermissionDefault); 17] = [
    ("soulrewards.use", PermissionDefault::True),
    ("soulrewards.daily", PermissionDefault::True),
    ("soulrewards.weekly", PermissionDefault::True),
    ("soulrewards.monthly", PermissionDefault::True),
    ("soulrewards.settings", PermissionDefault::True),
    ("soulrewards.settings.joinnotification", PermissionDefault::True),
    ("soulrewards.settings.autoclaim", PermissionDefault::True),
    ("soulrewards.daily.premium", PermissionDefault::False),
    ("soulrewards.weekly.premium", PermissionDefault::False),
    ("soulrewards.monthly.premium", PermissionDefault::False),
    ("soulrewards.bypass.playtime", PermissionDefault::False),
    ("soulrewards.bypass.freeslots", PermissionDefault::False),
    ("soulrewards.bypass.disabledworlds", PermissionDefault::False),
    ("soulrewards.claim.others", PermissionDefault::Op),
    ("soulrewards.reset", PermissionDefault::Op),
    ("soulrewards.reload", PermissionDefault::Op),
    ("soulrewards.help", PermissionDefault::True),
];

/// Who a command answers. Kept for answers that come later.
#[derive(Clone, Copy, Debug)]
pub struct Replier(Option<Uuid>);

impl Replier {
    /// The sender of a command.
    #[must_use]
    pub fn of(inv: &Invocation<'_>) -> Replier {
        Replier(match inv.sender() {
            Sender::Player(player) => Some(player),
            _ => None,
        })
    }

    /// The player, unless the console asks.
    #[must_use]
    pub fn player(self) -> Option<Uuid> {
        self.0
    }

    /// Sends a markup line, without its tags to the console.
    pub fn line(self, markup: &str) -> Result<()> {
        match self.0 {
            Some(player) => Player::new(player).send(Text::mini(&shown(Some(player), markup.to_owned()))),
            None => {
                soulshale_plugin::info!("{}", strip(&shown(None, markup.to_owned())));
                Ok(())
            }
        }
    }

    /// Sends a message of `lang/` with the prefix.
    pub fn say(self, core: &Core, key: &str, values: &[(&str, &str)]) -> Result<()> {
        let catalog = core.catalog();
        let lang = catalog.lang.of(self.0);
        self.line(&format!("{}{}", lang.raw("prefix", &[]), lang.raw(key, values)))
    }
}

pub fn literal(name: &str) -> Node {
    Node::literal(name)
}

pub fn word(name: &str) -> Node {
    Node::argument(name, ArgType::Word)
}

/// A word with fixed suggestions.
pub fn choice(name: &str, choices: &'static [&'static str]) -> Node {
    word(name).suggests(move |_: &SoulRewards, _: &Ctx<'_>, _: &SuggestRequest<'_>| {
        Ok(choices.iter().map(|&c| c.to_owned()).collect())
    })
}

/// A player name with the online players suggested.
pub fn name_arg() -> Node {
    word("player").suggests(|_: &SoulRewards, _: &Ctx<'_>, inv: &SuggestRequest<'_>| {
        // Who is hidden from the sender is not named.
        let hidden = match inv.sender() {
            Sender::Player(player) => Player::new(player).hidden()?,
            _ => Vec::new(),
        };
        let online = Player::online()?;
        online
            .iter()
            .filter(|p| !hidden.iter().any(|h| h.to_u128() == p.uuid().to_u128()))
            .map(Player::name)
            .collect()
    })
}

/// Registers the permissions and commands.
pub fn register(load: &mut Load<SoulRewards, Concurrent>) -> Result<()> {
    for (node, default) in PERMISSIONS {
        load.permission(node, default)?;
    }
    for name in ["rewards", "rws"] {
        load.command(literal(name).executes(player::menu))?;
    }
    for name in ["reward", "rw"] {
        load.command(admin::add(player::add(literal(name).executes(player::help))))?;
    }
    Ok(())
}
