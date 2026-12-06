//! Pack 9/10 primitives (ported from the pack-9-10-rules branch of the archived SWB-RL engine):
//! clues, PP spending, hand stat swap / banish, same-name destruction and
//! destroyed-follower history summons.

use super::*;
use crate::illegal;

impl Engine {
    fn op_with(effect: &OpRef, f: impl FnOnce(&mut Op)) -> OpRef {
        let mut o: Op = (**effect).clone();
        f(&mut o);
        OpRef::new(o)
    }

    pub fn is_clue_amulet(e: &BoardCard) -> bool {
        matches!(e, BoardCard::Amulet(a) if a.definition.has_ability(crate::kw::AbilityKeyword::Clue))
    }

    pub fn clue_amulet_ids(&self, pi: i64) -> Vec<i64> {
        self.p(pi).board.iter().filter(|e| Self::is_clue_amulet(e)).map(|e| e.entity_id()).collect()
    }

    /// `_initialize_clue`: a Clue amulet enters with one clue and absorbs
    /// every other allied Clue amulet (banished, clues summed).
    pub fn initialize_clue(&mut self, eid: i64, pi: i64) {
        let existing: Vec<i64> = self.clue_amulet_ids(pi).into_iter().filter(|&x| x != eid).collect();
        let before: i64 = existing
            .iter()
            .map(|&x| self.find_board_entity(Some(x)).as_amulet().map_or(0, |a| a.clue_count))
            .sum();
        self.find_board_entity_mut(eid).as_amulet_mut().unwrap().clue_count = before + 1;
        for x in existing {
            if self.try_find_board_entity(x).is_some() {
                if let Some(a) = self.find_board_entity_mut(x).as_amulet_mut() {
                    a.clue_count = 0;
                }
            }
            self.banish_board_entity(x, pi, None);
        }
    }

    pub fn execute_consume_clues(&mut self, effect: &OpRef, fid: u64) {
        let f = self.fr(fid).clone();
        let cid = match self.clue_amulet_ids(f.controller).first() {
            None => return,
            Some(&c) => c,
        };
        let a = self.find_board_entity_mut(cid).as_amulet_mut().unwrap();
        if a.clue_count < effect.amount {
            return;
        }
        a.clue_count -= effect.amount;
        if a.clue_count == 0 {
            a.pending_destroy = true;
        }
        if !effect.earth_rite_operations.is_empty() {
            self.queue_effects_from_frame(&f, effect.earth_rite_operations.clone(), "证据", None);
        }
    }

    pub fn execute_spend_mana(&mut self, effect: &OpRef, fid: u64) {
        let f = self.fr(fid).clone();
        if self.p(f.controller).mana < effect.amount {
            return;
        }
        self.commit_extra_pp_for_cost(f.controller, effect.amount);
        self.pm(f.controller).mana -= effect.amount;
        if !effect.earth_rite_operations.is_empty() {
            self.queue_effects_from_frame(&f, effect.earth_rite_operations.clone(), "消耗能量点", None);
        }
    }

    /// Hand listener `swap_stats`: swap displayed attack and defense through
    /// one permanent stat modifier.
    pub fn execute_swap_stats(&mut self, fid: u64, target_id: Option<i64>) {
        let controller = self.fr(fid).controller;
        let (owner, hi) = self.find_hand_card_with_owner(target_id);
        if owner != controller {
            illegal!("Hand stat swap target belongs to the wrong player");
        }
        let hc = &self.p(owner).hand[hi];
        if !hc.definition.is_follower {
            illegal!("Hand stat swap target must be a follower");
        }
        let attack = hc.attack().unwrap_or(0);
        let life = hc.life().unwrap_or(0);
        let raw_attack = hc.definition.attack.unwrap_or(0) + hc.stat_modifiers.iter().map(|m| m.attack_delta).sum::<i64>();
        let raw_life = hc.definition.life.unwrap_or(0) + hc.stat_modifiers.iter().map(|m| m.health_delta).sum::<i64>();
        let mid = self.allocate_modifier_id();
        self.pm(owner).hand[hi].add_stat_modifier(StatModifier {
            modifier_id: mid,
            attack_delta: life - raw_attack,
            health_delta: attack - raw_life,
            duration: ModifierDuration::Permanent.as_str().into(),
            expires_for_player: None,
        });
    }

    /// `banish_hand`: the card leaves the hand for the banished zone; no
    /// leave-play events.
    pub fn execute_banish_hand(&mut self, fid: u64, target_id: Option<i64>) {
        let Some(t) = target_id else { return };
        let controller = self.fr(fid).controller;
        let Some(i) = self.p(controller).hand_entity_ids.iter().position(|&x| x == t) else { return };
        let p = self.pm(controller);
        let hc = p.hand.remove(i);
        p.hand_entity_ids.remove(i);
        p.banished.push(hc.definition);
    }

    /// `destroy_same_name`: effect-destroy every enemy follower sharing the
    /// bound snapshot's name.
    pub fn execute_destroy_same_name(&mut self, effect: &OpRef, fid: u64, target_id: Option<i64>) {
        let Some(snap) = self.bound_snapshot_for_effect(effect, fid, target_id) else { return };
        let f = self.fr(fid);
        let (controller, seid, scid) = (f.controller, f.source_entity_id, f.source_card_id);
        let ids: Vec<i64> = self
            .p(1 - controller)
            .board
            .iter()
            .filter(|e| e.is_unit() && e.definition().name == snap.card_name)
            .map(|e| e.entity_id())
            .collect();
        for id in ids {
            let alive = matches!(self.try_find_board_entity(id), Some(BoardCard::Unit(u)) if u.health > 0);
            if alive {
                self.attempt_effect_destroy_unit(id, controller, seid, Some(scid));
            }
        }
    }

    /// `_destroyed_follower_choices`.
    fn destroyed_follower_choices(&mut self, effect: &OpRef, fid: u64) -> Vec<i64> {
        let controller = self.fr(fid).controller;
        let mut records: Vec<(i64, Card)> = self
            .state
            .destroyed_followers
            .iter()
            .filter(|r| r.owner == controller)
            .filter(|r| effect.history_filter.as_ref().map_or(true, |f| crate::eval::hand_filter_matches_card(f, r.definition)))
            .map(|r| (r.death_sequence, r.definition))
            .collect();
        records.sort_by_key(|r| r.0);
        if effect.highest_base_cost_only && !records.is_empty() {
            let hi = records.iter().map(|r| r.1.cost).max().unwrap();
            records.retain(|r| r.1.cost == hi);
        }
        if effect.distinct_card_names {
            let mut seen: Vec<&str> = vec![];
            records.retain(|r| {
                if seen.contains(&&*r.1.name) {
                    false
                } else {
                    seen.push(&r.1.name);
                    true
                }
            });
        }
        if records.is_empty() {
            return vec![];
        }
        if effect.kind == EffectKind::SummonDestroyedFollowers {
            let slots = self.cfg.max_board as i64 - self.p(controller).board.len() as i64;
            let count = effect.amount.min(slots.max(0)).min(records.len() as i64).max(0) as usize;
            return self.rng.sample(&records, count).into_iter().map(|r| r.1.card_id).collect();
        }
        (0..effect.amount.max(0)).map(|_| self.rng.choice(&records).1.card_id).collect()
    }

    pub fn execute_summon_destroyed_followers(&mut self, effect: &OpRef, fid: u64) {
        for cid in self.destroyed_follower_choices(effect, fid) {
            let op = Self::op_with(effect, |o| {
                o.kind = EffectKind::Summon;
                o.target = TargetKind::OwnLeader;
                o.card_id = Some(cid);
                o.target_key = None;
            });
            self.execute_summon(&op, fid);
        }
    }

    pub fn execute_copy_destroyed_followers_to_deck(&mut self, effect: &OpRef, fid: u64) {
        for cid in self.destroyed_follower_choices(effect, fid) {
            let op = Self::op_with(effect, |o| {
                o.kind = EffectKind::AddCardToDeck;
                o.card_id = Some(cid);
            });
            self.execute_add_card_to_deck(&op, fid);
        }
    }

    pub fn execute_summon_source_card(&mut self, effect: &OpRef, fid: u64) {
        let scid = self.fr(fid).source_card_id;
        let op = Self::op_with(effect, |o| {
            o.kind = EffectKind::Summon;
            o.card_id = Some(scid);
        });
        self.execute_summon(&op, fid);
    }
}
