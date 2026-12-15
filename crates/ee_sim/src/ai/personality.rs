//! The computer player's personality and its switches (were EECPTrace.cpp's, the AI Thread cluster's round 8; the
//! trace's two flags too since player/tech round 7, when EECPTrace.cpp went):
//! the player's personality (aipersonalities.yaml, or EE_AI_PERSONALITY's, TEST ONLY), the rules' switches with
//! their EE_AI_EXP experiments (TEST ONLY) on or off, the difficulty's cheats narrowed by EE_AI_CHEATS, and the
//! first read of the configured trace flag during computer-player startup.
//!
//! The rules are the game's (`EEGetRules()`'s Rust owner, bound by the civilization manager: `tech::civ::rules`).
//! Personality names are resolved lazily once the rules have been installed.

#[cfg(not(test))]
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use ee_data::generated::rules_gen::{AIPersonalityRule, AIPersonalityRules};

use super::switches;

#[derive(Debug, Default)]
pub(super) struct TraceFlags {
    environment: OnceLock<bool>,
    game_log: AtomicBool,
}

impl TraceFlags {
    fn initialize(&self, read: impl FnOnce() -> bool) {
        self.environment.get_or_init(read);
    }

    fn hashes(&self) -> bool {
        self.environment.get().copied().unwrap_or(false)
    }

    fn decisions(&self) -> bool {
        self.hashes() || self.game_log.load(Ordering::Relaxed)
    }
}

/// Read the trace option with the computer player's initial personality
/// settings. Earlier probes during player setup must leave it unset.
#[cfg(not(test))]
pub(crate) fn initialize_trace(session: &super::Session) {
    session.traces.flags.initialize(|| session.inputs().trace);
}

#[cfg(not(test))]
pub(crate) fn trace_on(session: &super::Session) -> bool {
    session.traces.flags.decisions()
}

#[cfg(not(test))]
pub(super) fn trace_hash_on(session: &super::Session) -> bool {
    session.traces.flags.hashes()
}

#[cfg(not(test))]
pub(super) fn set_trace_on(session: &super::Session) {
    session.traces.flags.game_log.store(true, Ordering::Relaxed);
}

/// A personality's position in the rules (-1: none): EE_AI_PERSONALITY's names.
fn find(rules: &AIPersonalityRules, name: &str) -> i32 {
    rules.personalities.iter().position(|p| p.id == name.as_bytes()).map_or(-1, |k| k as i32)
}

impl super::Session {
    /// Resolve rule names after database startup, retaining the resulting seat
    /// assignments only for this AI session. Never call the debug host under
    /// a rules guard or during OnceLock initialization.
    pub fn switches(&self) -> &switches::Switches {
        let mut warnings = Vec::new();
        let switches = self.switches.get_or_init(|| {
            let inputs = self.inputs();
            switches::parse(
                inputs.personalities.as_deref(),
                inputs.demand.as_deref(),
                inputs.cheats.as_deref(),
                inputs.experiments.as_deref(),
                &mut |name| find(&crate::tech::civ::rules().ai_personalities, name),
                &mut |line| warnings.push(line),
            )
        });
        #[cfg(not(test))]
        for warning in warnings {
            super::next_game::debug_out(&CString::new(warning).unwrap_or_default());
        }
        switches
    }
}

/// `EEAIPersonalityRules::ForPlayer`: the assignment's personality for player `id` (n takes `assign[(n - 1) %
/// size]`; the first for a bad position; "balanced"'s defaults without any).
pub fn for_player(rules: &AIPersonalityRules, id: u64) -> AIPersonalityRule {
    assigned_position(rules, id).map_or_else(balanced, |k| rules.personalities[k].clone())
}

fn balanced() -> AIPersonalityRule {
    AIPersonalityRule { id: b"balanced".to_vec(), ..AIPersonalityRule::default() }
}

fn assigned_position(rules: &AIPersonalityRules, id: u64) -> Option<usize> {
    if rules.personalities.is_empty() {
        return None;
    }
    if rules.assign.is_empty() {
        return Some(0);
    }
    let index = (id.saturating_sub(1) % rules.assign.len() as u64) as usize;
    let k = rules.assign[index] as usize;
    Some(if k < rules.personalities.len() { k } else { 0 })
}

/// `kEECPClaimRange` (the strategy's claim range is the Lua verbs', data/ai/lib/verbs.lua)
pub const CLAIM_RANGE: i32 = 25;

impl switches::Switches {
    /// The position of the player's personality in `rules` (None: the "balanced" defaults of no list).
    fn position(&self, rules: &AIPersonalityRules, id: u64) -> Option<usize> {
        let k = switches::pick(&self.personalities, id).copied().unwrap_or(-1);
        if k >= 0 && (k as usize) < rules.personalities.len() {
            return Some(k as usize);
        }
        assigned_position(rules, id)
    }

    /// `EECPPersonality`: the player's personality.
    pub fn rule(&self, id: u64) -> AIPersonalityRule {
        let guard = crate::tech::civ::rules();
        let rules = &guard.ai_personalities;
        match self.position(rules, id) {
            Some(k) => rules.personalities[k].clone(),
            None => balanced(),
        }
    }

    /// `EECPExperiment`
    pub fn experiment(&self, id: u64, name: &str) -> bool {
        switches::experiment(self, id, name)
    }

    /// on when `on` names an experiment, else the rule unless `off` does
    fn rule_on(&self, id: u64, rule: bool, on: &str, off: &str) -> bool {
        if self.experiment(id, on) {
            return true;
        }
        rule && !self.experiment(id, off)
    }

    /// military.militia; TEST ONLY: EE_AI_EXP nomilitia
    pub fn militia_on(&self, id: u64) -> bool {
        self.rule(id).militia && !self.experiment(id, "nomilitia")
    }
    /// economy.coast_fishing; nofish
    pub fn coast_fishing_on(&self, id: u64) -> bool {
        self.rule(id).coast_fishing && !self.experiment(id, "nofish")
    }
    /// military.militia_towers; nomtower
    pub fn militia_towers_on(&self, id: u64) -> bool {
        self.rule(id).militia_towers && !self.experiment(id, "nomtower")
    }
    /// military.prehistoric_army (0: none); prearmy4 (the owner's "maybe 4 clubmen before stone"), noprearmy
    pub fn prehistoric_army(&self, id: u64) -> i32 {
        if self.experiment(id, "prearmy4") {
            return 4;
        }
        if self.experiment(id, "noprearmy") {
            0
        } else {
            self.rule(id).prehistoric_army
        }
    }
    /// economy.forage_patches; foodeco, nofoodeco
    pub fn forage_patches_on(&self, id: u64) -> bool {
        self.rule_on(id, self.rule(id).forage_patches, "foodeco", "nofoodeco")
    }
    /// economy.claim_needed; goldfix, nogoldfix
    pub fn claim_needed_on(&self, id: u64) -> bool {
        self.rule_on(id, self.rule(id).claim_needed, "goldfix", "nogoldfix")
    }
    /// military.naval_flee; navalflee, nonavalflee
    pub fn naval_flee_on(&self, id: u64) -> bool {
        self.rule_on(id, self.rule(id).naval_flee, "navalflee", "nonavalflee")
    }
    /// economy.early_town_centers (0: the original's timers); noupgrade, nonoupgrade
    pub fn early_town_centers(&self, id: u64) -> i32 {
        if self.experiment(id, "noupgrade") {
            return 2;
        }
        if self.experiment(id, "nonoupgrade") {
            0
        } else {
            self.rule(id).early_town_centers
        }
    }
    /// economy.early_trainers (0: no cap); fewbarracks, manybarracks
    pub fn early_trainers(&self, id: u64) -> i32 {
        if self.experiment(id, "fewbarracks") {
            return 2;
        }
        if self.experiment(id, "manybarracks") {
            0
        } else {
            self.rule(id).early_trainers
        }
    }
    /// economy.patch_expand; patchexpand, nopatchexpand
    pub fn patch_expand_on(&self, id: u64) -> bool {
        self.rule_on(id, self.rule(id).patch_expand, "patchexpand", "nopatchexpand")
    }
    /// epoch_pressure.safe_bonus; safedash, nosafedash
    pub fn safe_bonus(&self, id: u64) -> f32 {
        if self.experiment(id, "safedash") {
            return 0.25;
        }
        if self.experiment(id, "nosafedash") {
            0.0
        } else {
            self.rule(id).safe_bonus
        }
    }
    /// not military.stone_attacks; stonepeace, nostonepeace
    pub fn stone_peace_on(&self, id: u64) -> bool {
        self.rule_on(id, !self.rule(id).stone_attacks, "stonepeace", "nostonepeace")
    }
    /// not military.prehistoric_attacks; prepeace, noprepeace
    pub fn prehistoric_peace_on(&self, id: u64) -> bool {
        self.rule_on(id, !self.rule(id).prehistoric_attacks, "prepeace", "noprepeace")
    }
    /// economy.forage_patches with the claim range; oldpatches keeps forage_patches without it
    pub fn claim_range_on(&self, id: u64) -> bool {
        self.forage_patches_on(id) && !self.experiment(id, "oldpatches")
    }
    /// epoch_pressure.stone_span in minutes (0: the timer); stone22, stone30, nostone
    pub fn stone_span(&self, id: u64) -> f32 {
        if self.experiment(id, "stone22") {
            return 22.0;
        }
        if self.experiment(id, "stone30") {
            return 30.0;
        }
        if self.experiment(id, "nostone") {
            0.0
        } else {
            self.rule(id).stone_span
        }
    }
    /// economy.demand_split; TEST ONLY: EE_AI_DEMAND overrides it
    pub fn demand_split_on(&self, id: u64) -> bool {
        let demand = switches::pick(&self.demand, id).copied();
        demand.unwrap_or_else(|| self.rule(id).demand_split)
    }

    /// `EECPCheats`: the game's difficulty's cheats (gameoptions.yaml ai_cheats) narrowed by EE_AI_CHEATS (player
    /// `id`'s set; 0: no player, player 1's).
    pub fn cheats(&self, id: u64, difficulty: u32) -> i32 {
        let mask = switches::pick(&self.cheats, id).copied().unwrap_or(switches::CHEAT_ALL);
        let list = &crate::tech::civ::rules().game_options.difficulties;
        list.get(difficulty as usize).map_or(0, |d| d.ai_cheats) & mask
    }

    /// `EECPCheatOn`: whether that cheat stays on
    pub fn cheat_on(&self, id: u64, difficulty: u32, cheat: i32) -> bool {
        self.cheats(id, difficulty) & cheat != 0
    }

    /// `EECPCheatNames`: the cheats that are on ("cost,reveal,..." or "none")
    pub fn cheat_names(&self, id: u64, difficulty: u32) -> String {
        switches::cheat_names(self.cheats(id, difficulty))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probes_before_player_init_do_not_cache_a_disabled_trace() {
        let flags = TraceFlags::default();
        assert!(!flags.decisions());
        assert!(!flags.hashes());
        flags.initialize(|| true);
        flags.initialize(|| panic!("second player must reuse session switches"));
        assert!(flags.hashes() && flags.decisions());
    }

    #[test]
    fn logging_enables_decisions_without_sim_hashes() {
        let session = crate::ai::Session::default();
        let flags = &session.traces.flags;
        flags.game_log.store(true, Ordering::Relaxed);
        flags.initialize(|| false);
        assert!(flags.decisions());
        assert!(!flags.hashes());
        let second = TraceFlags::default();
        assert!(!second.decisions());
        second.initialize(|| true);
        assert!(second.hashes() && second.decisions());
    }

    fn rules(n: usize, assign: Vec<i32>) -> AIPersonalityRules {
        AIPersonalityRules {
            personalities: (0..n)
                .map(|k| AIPersonalityRule { id: format!("p{k}").into_bytes(), ..AIPersonalityRule::default() })
                .collect(),
            assign,
        }
    }

    #[test]
    fn players_take_the_assignment_in_turn() {
        let r = rules(3, vec![2, 0]);
        let settings = switches::Switches::default();
        assert_eq!(for_player(&r, 1).id, b"p2");
        assert_eq!(for_player(&r, 2).id, b"p0");
        assert_eq!(for_player(&r, 3).id, b"p2");
        // player 0 takes the first entry; a bad position the first personality
        assert_eq!(for_player(&r, 0).id, b"p2");
        assert_eq!(for_player(&rules(2, vec![5]), 4).id, b"p0");
        assert_eq!(for_player(&rules(2, vec![]), 4).id, b"p0");
        assert_eq!(for_player(&rules(0, vec![]), 4).id, b"balanced");
        assert_eq!(settings.position(&r, 2), Some(0));
        assert_eq!(settings.position(&rules(0, vec![]), 2), None);
    }

    #[test]
    fn names_find_their_position() {
        let r = rules(3, vec![0]);
        assert_eq!(find(&r, "p1"), 1);
        assert_eq!(find(&r, "nope"), -1);
    }

    #[test]
    fn the_switches_follow_the_default_rules_without_experiments() {
        let settings = switches::Switches::default();
        let p = settings.rule(2);
        assert_eq!(settings.militia_on(2), p.militia);
        assert_eq!(settings.stone_peace_on(2), !p.stone_attacks);
        assert_eq!(settings.prehistoric_peace_on(2), !p.prehistoric_attacks);
        assert_eq!(settings.claim_range_on(2), settings.forage_patches_on(2));
        assert_eq!(settings.stone_span(2), p.stone_span);
        assert_eq!(settings.early_trainers(2), p.early_trainers);
        assert!(!settings.experiment(2, "nomilitia"));
        assert_eq!(settings.cheats(2, 1) & !switches::CHEAT_ALL, 0);
        assert_eq!(settings.cheats(2, u32::MAX), 0);
        assert_eq!(settings.cheat_names(2, u32::MAX), "none");
    }

    #[test]
    fn override_lists_are_local_to_the_player_session() {
        let configured = crate::ai::Session::default();
        configured.configure(crate::ai::Inputs {
            demand: Some("0/1".into()),
            experiments: Some("stone22/nomilitia+stone30".into()),
            cheats: Some("none/all".into()),
            ..Default::default()
        });
        let local = configured.switches();
        assert!(!local.demand_split_on(1));
        assert!(local.demand_split_on(2));
        assert_eq!(local.stone_span(1), 22.0);
        assert_eq!(local.stone_span(2), 30.0);
        assert_eq!(local.experiment_names(4), c",nomilitia,stone30,");
        assert_eq!(local.cheats, [0, switches::CHEAT_ALL]);
        let other = crate::ai::Session::default();
        assert_eq!(other.switches(), &switches::Switches::default());
    }
}
