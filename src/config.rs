//! `config.yml` as typed settings. Whatever is wrong is listed and left at its default.

use yaml_rust2::Yaml;

use crate::lang::BUILT_IN;
use crate::logic::action::{Action, item_id};
use crate::logic::reward::{ALL, Reward};
use crate::logic::yaml;

/// The most lines a reward may have.
const MOST_LINES: usize = 40;
/// The longest cooldown, ten years.
const MOST_HOURS: u32 = 87_600;
const HOUR: u64 = 3_600_000;
/// Reward slots lie in the first four rows; the fifth is the bar.
const REWARD_SLOTS: u32 = 36;
/// The slot of the summary.
pub const INFO_SLOT: u32 = 4;

/// One reward as configured.
#[derive(Clone, Debug, Default)]
pub struct RewardDef {
    /// Whether it can be claimed.
    pub enabled: bool,
    /// Milliseconds from one claim to the next.
    pub cooldown: u64,
    /// `false` when `cooldown-hours` cannot be used and the default stands in.
    pub cooldown_sure: bool,
    /// A new player may claim at once.
    pub open_on_first_join: bool,
    /// Its slot in the menu.
    pub slot: u32,
    /// The item shown while it is open.
    pub icon: String,
    /// The item shown while it is not.
    pub claimed_icon: String,
    /// Menu lines in place of the built list.
    pub description: Vec<String>,
    /// Those of other languages, from `description_de` and the like.
    pub descriptions: Vec<(String, Vec<String>)>,
    /// What it gives.
    pub actions: Vec<Action>,
    /// What it gives with the premium permission.
    pub premium: Vec<Action>,
}

impl RewardDef {
    /// The description for a reader of `family`.
    #[must_use]
    pub fn description_for(&self, family: &str) -> &[String] {
        let own = self.descriptions.iter().find(|(f, _)| f == family);
        own.map_or(&self.description, |(_, lines)| lines)
    }

    /// The lines for a player with or without premium.
    #[must_use]
    pub fn lines(&self, premium: bool) -> &[Action] {
        if premium && !self.premium.is_empty() { &self.premium } else { &self.actions }
    }
}

/// The settings.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The language of everyone; `None` follows each player's client.
    pub language: Option<String>,
    /// `language: en_us` of a file of version 1, where it was the default: read as `auto`.
    pub old_language: bool,
    /// Play time needed before the first claim, in minutes.
    pub play_minutes: u64,
    /// Refuse claims whose items do not fit.
    pub check_room: bool,
    /// Worlds without claims.
    pub disabled_worlds: Vec<String>,
    /// Tell everyone about claims.
    pub announce: bool,
    /// The menu stays after a claim.
    pub keep_menu: bool,
    /// The menu has a settings button.
    pub settings_button: bool,
    /// Ticks between joining and the reminder or automatic claim.
    pub join_delay: u64,
    /// The reminder for a player who never chose.
    pub notify_default: bool,
    /// The automatic claim for a player who never chose.
    pub auto_default: bool,
    /// Sound of the opening menu.
    pub sound_menu: String,
    /// Sound of a claim.
    pub sound_claim: String,
    /// Sound of a click on a locked reward.
    pub sound_unavailable: String,
    /// Sound of the reminder.
    pub sound_reminder: String,
    /// By [`Reward::index`].
    pub rewards: [RewardDef; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: None,
            old_language: false,
            play_minutes: 30,
            check_room: true,
            disabled_worlds: Vec::new(),
            announce: true,
            keep_menu: true,
            settings_button: true,
            join_delay: 60,
            notify_default: true,
            auto_default: false,
            sound_menu: "minecraft:block.chest.open".to_owned(),
            sound_claim: "minecraft:entity.player.levelup".to_owned(),
            sound_unavailable: "minecraft:block.note_block.bass".to_owned(),
            sound_reminder: "minecraft:block.note_block.pling".to_owned(),
            rewards: Default::default(),
        }
    }
}

struct Reader<'a> {
    problems: &'a mut Vec<String>,
}

impl Reader<'_> {
    fn flag(&mut self, map: &Yaml, key: &str, default: bool) -> bool {
        self.value(map, key, default, yaml::flag)
    }

    /// On unless the file says otherwise. A value that is neither on nor off counts as off:
    /// whoever wrote it most likely meant to switch the reward off.
    fn enabled(&mut self, map: &Yaml, place: &str) -> bool {
        let node = &map["enabled"];
        if node.is_badvalue() {
            return true;
        }
        yaml::flag(node).unwrap_or_else(|| {
            self.problems
                .push(format!("config.yml: {place}.enabled is not true or false, the reward is off"));
            false
        })
    }

    fn number(&mut self, map: &Yaml, key: &str, default: u32, most: u32) -> u32 {
        self.value(map, key, default, |v| yaml::count(v, most))
    }

    fn text(&mut self, map: &Yaml, key: &str, default: &str) -> String {
        self.value(map, key, default.to_owned(), yaml::text)
    }

    fn value<T>(&mut self, map: &Yaml, key: &str, default: T, read: impl Fn(&Yaml) -> Option<T>) -> T {
        let node = &map[key];
        if node.is_badvalue() {
            return default;
        }
        read(node).unwrap_or_else(|| {
            self.problems.push(format!("config.yml: {key} is not usable, using the default"));
            default
        })
    }

    fn item(&mut self, map: &Yaml, key: &str, default: &str) -> String {
        let text = self.text(map, key, default);
        item_id(&text).unwrap_or_else(|| {
            self.problems.push(format!("config.yml: {key}: {text} is not an item id"));
            default.to_owned()
        })
    }

    fn actions(&mut self, map: &Yaml, key: &str, place: &str) -> Vec<Action> {
        let mut lines = yaml::texts(&map[key]);
        if lines.len() > MOST_LINES {
            self.problems.push(format!("config.yml: {place}.{key} has more than {MOST_LINES} lines"));
            lines.truncate(MOST_LINES);
        }
        let mut out = Vec::new();
        for line in lines {
            match Action::parse(&line) {
                Ok(action) => out.push(action),
                Err(e) => self.problems.push(format!("config.yml: {place}.{key}: {e}")),
            }
        }
        out
    }

    fn reward(&mut self, root: &Yaml, reward: Reward, fallback_slot: u32) -> RewardDef {
        let map = &root["rewards"][reward.id()];
        let place = format!("rewards.{}", reward.id());
        let hours = [24, 168, 720].get(reward.index()).copied().unwrap_or(24);
        let problems = self.problems.len();
        let mut hours = self.number(map, "cooldown-hours", hours, MOST_HOURS);
        if hours == 0 {
            self.problems.push(format!("config.yml: {place}.cooldown-hours must be at least 1"));
            hours = 1;
        }
        // Saved waits are cut to the cooldown only when it is what the file means.
        let cooldown_sure = self.problems.len() == problems;
        let mut slot = self.number(map, "slot", fallback_slot, REWARD_SLOTS);
        if slot >= REWARD_SLOTS || slot == INFO_SLOT {
            self.problems.push(format!("config.yml: {place}.slot must be 0 to 35 and not 4"));
            slot = fallback_slot;
        }
        let def = RewardDef {
            enabled: self.enabled(map, &place),
            cooldown: u64::from(hours) * HOUR,
            cooldown_sure,
            open_on_first_join: self.flag(map, "available-on-first-join", reward == Reward::Daily),
            slot,
            icon: self.item(map, "icon", "minecraft:chest_minecart"),
            claimed_icon: self.item(map, "claimed-icon", "minecraft:minecart"),
            description: yaml::texts(&map["description"]),
            descriptions: yaml::entries(map)
                .filter_map(|(key, lines)| {
                    Some((key.strip_prefix("description_")?.to_owned(), yaml::texts(lines)))
                })
                .collect(),
            actions: self.actions(map, "rewards", &place),
            premium: self.actions(map, "premium-rewards", &place),
        };
        if def.enabled && def.actions.is_empty() {
            self.problems.push(format!("config.yml: {place} has no reward lines and is switched off"));
            return RewardDef { enabled: false, ..def };
        }
        def
    }
}

impl Settings {
    /// Reads the file. Only a file that is no YAML at all is an error.
    pub fn read(text: &str, problems: &mut Vec<String>) -> Result<Settings, String> {
        let root = yaml::parse(text)?;
        let base = Settings::default();
        let mut read = Reader { problems };
        let join = &root["join"];
        let sounds = &root["sounds"];
        let seconds = read.number(join, "delay-seconds", 3, 600);
        let version = yaml::int(&root["config-version"]).unwrap_or(1);
        if !(1..=2).contains(&version) {
            read.problems.push(format!("config.yml: config-version {version} is not known, read as 2"));
        }
        let language = read.text(&root, "language", "auto").to_ascii_lowercase();
        let old_language = version == 1 && language == "en_us";
        let mut settings = Settings {
            language: Some(language).filter(|l| l != "auto" && !old_language),
            old_language,
            play_minutes: u64::from(read.number(&root, "required-play-minutes", 30, 1_000_000)),
            check_room: read.flag(&root, "check-free-slots", true),
            disabled_worlds: yaml::texts(&root["disabled-worlds"]),
            announce: read.flag(&root, "announce", true),
            keep_menu: read.flag(&root, "keep-menu-open", true),
            settings_button: read.flag(&root, "settings-button", true),
            join_delay: u64::from(seconds) * 20,
            notify_default: read.flag(join, "notify-by-default", true),
            auto_default: read.flag(join, "auto-claim-by-default", false),
            sound_menu: read.text(sounds, "menu-open", &base.sound_menu),
            sound_claim: read.text(sounds, "claim", &base.sound_claim),
            sound_unavailable: read.text(sounds, "unavailable", &base.sound_unavailable),
            sound_reminder: read.text(sounds, "reminder", &base.sound_reminder),
            rewards: Default::default(),
        };
        let [daily, weekly, monthly] = ALL;
        settings.rewards =
            [read.reward(&root, daily, 20), read.reward(&root, weekly, 22), read.reward(&root, monthly, 24)];
        let slots: Vec<u32> = settings.rewards.iter().map(|r| r.slot).collect();
        if (1..slots.len()).any(|i| slots[..i].contains(&slots[i])) {
            read.problems.push("config.yml: two rewards share a slot, using 20, 22 and 24".to_owned());
            for (def, slot) in settings.rewards.iter_mut().zip([20, 22, 24]) {
                def.slot = slot;
            }
        }
        if let Some(language) = &settings.language
            && !BUILT_IN.iter().any(|(name, _)| name == language)
        {
            read.problems.push(format!(
                "config.yml: there is no built-in language {language}; what lang/{language}.yml lacks is English"
            ));
        }
        Ok(settings)
    }

    /// A reward.
    #[must_use]
    pub fn reward(&self, reward: Reward) -> &RewardDef {
        let [daily, weekly, monthly] = &self.rewards;
        match reward {
            Reward::Daily => daily,
            Reward::Weekly => weekly,
            Reward::Monthly => monthly,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_config_has_no_problems() {
        let mut problems = Vec::new();
        let settings = Settings::read(include_str!("../defaults/config.yml"), &mut problems).unwrap();
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(settings.reward(Reward::Daily).cooldown, 24 * HOUR);
        assert_eq!(settings.reward(Reward::Monthly).slot, 24);
        assert!(ALL.iter().all(|r| settings.reward(*r).enabled && !settings.reward(*r).premium.is_empty()));
        assert!(!settings.reward(Reward::Weekly).open_on_first_join);
    }

    #[test]
    fn broken_values_are_listed_and_do_no_harm() {
        let mut problems = Vec::new();
        let text = "rewards:\n  daily:\n    cooldown-hours: 0\n    slot: 40\n    rewards: ['[item] stone', 'x']\n  \
                    weekly: {slot: 20, rewards: ['[levels] 1']}\nannounce: maybe\n";
        let settings = Settings::read(text, &mut problems).unwrap();
        assert_eq!(settings.reward(Reward::Daily).cooldown, HOUR);
        // Saved waits are not cut to a stand-in value.
        assert!(!settings.reward(Reward::Daily).cooldown_sure);
        assert!(settings.reward(Reward::Weekly).cooldown_sure);
        assert_eq!(settings.reward(Reward::Daily).actions.len(), 1);
        assert!(!settings.reward(Reward::Monthly).enabled);
        assert_eq!(settings.reward(Reward::Weekly).slot, 22);
        assert!(settings.announce);
        assert!(problems.len() >= 5, "{problems:?}");
        assert!(Settings::read("rewards: [", &mut problems).is_err());
    }

    #[test]
    fn a_mistyped_switch_turns_the_reward_off() {
        let mut problems = Vec::new();
        let text = "rewards:\n  daily: {enabled: fasle, rewards: ['[levels] 1']}\n  \
                    weekly: {rewards: ['[levels] 1']}\n  monthly: {enabled: 'yes', rewards: ['[levels] 1']}\n";
        let settings = Settings::read(text, &mut problems).unwrap();
        assert!(!settings.reward(Reward::Daily).enabled);
        assert!(settings.reward(Reward::Weekly).enabled);
        assert!(settings.reward(Reward::Monthly).enabled);
        assert_eq!(problems, ["config.yml: rewards.daily.enabled is not true or false, the reward is off"]);
    }

    #[test]
    fn without_a_readable_file_every_reward_is_off() {
        assert!(ALL.iter().all(|r| !Settings::default().reward(*r).enabled));
    }

    #[test]
    fn an_unknown_language_and_version_are_named() {
        let mut problems = Vec::new();
        Settings::read("config-version: 3\nlanguage: fr_fr\n", &mut problems).unwrap();
        assert!(problems.iter().any(|p| p.contains("config-version 3")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("fr_fr")), "{problems:?}");
    }

    #[test]
    fn the_language_follows_the_client_unless_one_is_meant() {
        let read = |text: &str| {
            let settings = Settings::read(text, &mut Vec::new()).unwrap();
            (settings.language, settings.old_language)
        };
        let fixed = |code: &str| (Some(code.to_owned()), false);
        assert_eq!(read(""), (None, false));
        assert_eq!(read("config-version: 2\nlanguage: AUTO\n"), (None, false));
        assert_eq!(read("config-version: 1\nlanguage: en_us\n"), (None, true));
        assert_eq!(read("config-version: 1\nlanguage: de_de\n"), fixed("de_de"));
        assert_eq!(read("config-version: 2\nlanguage: en_us\n"), fixed("en_us"));
    }

    #[test]
    fn a_description_per_language() {
        let text =
            "rewards:\n  daily: {description: [One], description_de: [Eins], rewards: ['[levels] 1']}\n";
        let settings = Settings::read(text, &mut Vec::new()).unwrap();
        let daily = settings.reward(Reward::Daily);
        assert_eq!(daily.description_for("de"), ["Eins"]);
        assert_eq!(daily.description_for("fr"), ["One"]);
    }

    #[test]
    fn premium_lines_fall_back_to_the_normal_ones() {
        let def = RewardDef { actions: vec![Action::Levels(1)], ..RewardDef::default() };
        assert_eq!(def.lines(true), def.lines(false));
    }
}
