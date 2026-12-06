//! Ported per-kind executors (batch 5): deck manipulation.

use super::*;
use crate::dict;
use crate::eval::{deck_filter_matches, deck_filter_matches_entry};
use crate::val::Val;
use crate::illegal;

impl Engine {
    pub fn execute_change_deck_cost(&mut self, effect: &OpRef, fid: u64) {
        let mode = match effect.mode {
            None => illegal!("CHANGE_DECK_COST requires a mode"),
            Some(m) => m,
        };
        let df = match &effect.deck_filter {
            None => illegal!("CHANGE_DECK_COST requires a deck filter"),
            Some(d) => d.clone(),
        };
        let f = self.fr(fid);
        let (controller, seid, scid) = (f.controller, f.source_entity_id, f.source_card_id);
        let n = self.p(controller).deck.len();
        for i in 0..n {
            let def = self.p(controller).deck[i].card;
            if !deck_filter_matches(&df, def) {
                continue;
            }
            let mid = self.allocate_modifier_id();
            let entry = &mut self.pm(controller).deck[i];
            let before = entry.cost();
            entry.mods.get_or_insert_with(Default::default).cost_modifiers.push(CostModifier {
                modifier_id: mid,
                mode: mode.as_str().into(),
                amount: effect.amount,
                duration: "permanent".into(),
                expires_for_player: None,
            });
            let after = entry.cost();
            let mut ev = GameEvent::new(EventType::DeckCardCostChanged, controller);
            ev.source_id = seid;
            ev.amount = after - before;
            ev.metadata = dict! {
                "source_card_id" => scid,
                "target_card_id" => def.card_id,
                "before" => before,
                "after" => after,
                "mode" => mode.as_str(),
                "requested_amount" => effect.amount,
            };
            self.emit(ev);
        }
    }

    pub fn execute_buff_deck_cards(&mut self, effect: &OpRef, fid: u64) {
        let df = match &effect.deck_filter {
            None => illegal!("BUFF_DECK_CARDS requires a deck filter"),
            Some(d) => d.clone(),
        };
        let f = self.fr(fid);
        let (controller, seid, scid) = (f.controller, f.source_entity_id, f.source_card_id);
        let n = self.p(controller).deck.len();
        let mut changed = 0;
        for i in 0..n {
            let def = self.p(controller).deck[i].card;
            if !deck_filter_matches(&df, def) {
                continue;
            }
            let mid = self.allocate_modifier_id();
            let entry = &mut self.pm(controller).deck[i];
            entry.mods.get_or_insert_with(Default::default).stat_modifiers.push(StatModifier {
                modifier_id: mid,
                attack_delta: effect.amount,
                health_delta: effect.secondary_amount,
                duration: "permanent".into(),
                expires_for_player: None,
            });
            changed += 1;
        }
        let mut ev = GameEvent::new(EventType::DeckFollowersBuffed, controller);
        ev.source_id = seid;
        ev.amount = changed;
        ev.metadata = dict! {
            "source_card_id" => scid,
            "attack_delta" => effect.amount,
            "health_delta" => effect.secondary_amount,
            "changed_count" => changed,
        };
        self.emit(ev);
    }

    pub fn execute_replace_deck(&mut self, effect: &OpRef, fid: u64) {
        if effect.card_ids.is_empty() {
            illegal!("REPLACE_DECK requires card_ids");
        }
        let mut defs: Vec<Card> = effect
            .card_ids
            .iter()
            .map(|&c| match rb().card(c) {
                None => illegal!("REPLACE_DECK could not resolve card {c}"),
                Some(d) => d,
            })
            .collect();
        if effect.shuffle {
            self.rng.shuffle(&mut defs);
        }
        let f = self.fr(fid);
        let (controller, seid, scid) = (f.controller, f.source_entity_id, f.source_card_id);
        let ti = if effect.target == TargetKind::EnemyLeader { 1 - controller } else { controller };
        let prev = self.p(ti).deck.len() as i64;
        let ids: Vec<i64> = defs.iter().map(|d| d.card_id).collect();
        self.pm(ti).deck = defs.into_iter().map(DeckEntry::plain).collect();
        let mut ev = GameEvent::new(EventType::DeckReplaced, ti);
        ev.source_id = seid;
        ev.amount = ids.len() as i64;
        ev.metadata = dict! {
            "source_card_id" => scid,
            "previous_count" => prev,
            "new_count" => ids.len() as i64,
            "card_ids" => Val::ints(&ids),
            "shuffled" => effect.shuffle,
        };
        self.emit(ev);
    }

    pub fn execute_banish_deck_duplicates(&mut self, fid: u64) {
        let f = self.fr(fid);
        let (controller, seid, scid) = (f.controller, f.source_entity_id, f.source_card_id);
        let mut seen: Vec<i64> = vec![];
        let mut kept: Vec<DeckEntry> = vec![];
        let mut banished: Vec<Card> = vec![];
        for e in &self.p(controller).deck {
            if !seen.contains(&e.card.card_id) {
                seen.push(e.card.card_id);
                kept.push(e.clone());
            } else {
                banished.push(e.card);
            }
        }
        if banished.is_empty() {
            return;
        }
        self.pm(controller).deck = kept;
        for d in &banished {
            self.pm(controller).banished.push(d);
            let mut ev = GameEvent::new(EventType::CardBanished, controller);
            ev.source_id = seid;
            ev.metadata = dict! {"source_card_id" => scid, "card_id" => d.card_id, "definition" => Val::Card(d), "from_zone" => "deck"};
            self.emit(ev);
        }
        let remaining = self.p(controller).deck.len() as i64;
        let mut ev = GameEvent::new(EventType::DeckDuplicatesBanished, controller);
        ev.source_id = seid;
        ev.amount = banished.len() as i64;
        ev.metadata = dict! {
            "source_card_id" => scid,
            "banished_card_ids" => Val::List(banished.iter().map(|d| Val::Int(d.card_id)).collect()),
            "remaining_count" => remaining,
        };
        self.emit(ev);
    }

    pub fn execute_banish_deck_filtered(&mut self, effect: &OpRef, fid: u64) {
        let df = match &effect.deck_filter {
            None => illegal!("BANISH_DECK_FILTERED requires a deck filter"),
            Some(d) => d.clone(),
        };
        let f = self.fr(fid).clone();
        let controller = f.controller;
        let mut kept = vec![];
        let mut banished: Vec<(Card, i64)> = vec![];
        for e in &self.p(controller).deck {
            if !deck_filter_matches_entry(&df, e) {
                kept.push(e.clone());
            } else {
                banished.push((e.card, e.cost()));
            }
        }
        self.pm(controller).deck = kept;
        for (d, c) in &banished {
            self.pm(controller).banished.push(d);
            let mut ev = GameEvent::new(EventType::CardBanished, controller);
            ev.source_id = f.source_entity_id;
            ev.metadata = dict! {
                "source_card_id" => f.source_card_id,
                "card_id" => d.card_id,
                "definition" => Val::Card(d),
                "from_zone" => "deck",
                "current_cost" => *c,
            };
            self.emit(ev);
        }
        let count = banished.len() as i64;
        if !effect.then_operations.is_empty() {
            let label = format!("{}/banished×{}", f.label, count);
            self.queue_effects_from_frame(&f, effect.then_operations.clone(), &label, Some(count));
        }
    }

    pub fn execute_set_empty_deck_outcome(&mut self, effect: &OpRef, fid: u64) {
        let outcome = match effect.empty_deck_outcome {
            None => illegal!("SET_EMPTY_DECK_OUTCOME requires empty_deck_outcome"),
            Some(o) => o,
        };
        let f = self.fr(fid);
        let (controller, seid, scid) = (f.controller, f.source_entity_id, f.source_card_id);
        let ti = if effect.target == TargetKind::EnemyLeader { 1 - controller } else { controller };
        let prev = self.p(ti).empty_deck_outcome;
        self.pm(ti).empty_deck_outcome = outcome;
        let mut ev = GameEvent::new(EventType::EmptyDeckOutcomeChanged, ti);
        ev.source_id = seid;
        ev.metadata = dict! {"source_card_id" => scid, "previous" => prev.as_str(), "current" => outcome.as_str()};
        self.emit(ev);
    }
}
