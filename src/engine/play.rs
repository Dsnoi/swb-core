//! `_play_card` and the per-type play routes, `_start_effects`, `_queue_effects`.

use super::*;
use crate::val::ObjRef;
use crate::dict;
use crate::illegal;
use crate::val::Val;

const GILDARIA_CARD_ID: i64 = 10224110;
const ANATHEMA_GILDARIA_CARD_ID: i64 = 10724110;
const SUPREMACY_CARD_ID: i64 = 10301310;
const RUNE_ABYSS_CARD_ID: i64 = 90034330;
pub(super) const RUNE_ABYSS_PLAY_FAITH: &str = "rune_abyss_play_faith";

#[derive(Default, Clone)]
pub struct StartOpts {
    pub move_source_to_graveyard: bool,
    pub fusion_materials: Option<Vec<FusionMaterial>>,
    pub source_snapshot: Option<SourceStateSnapshot>,
    pub source_spellboost_count: i64,
    pub source_cost: Option<i64>,
    pub attack_target_entity_id: Option<i64>,
}

pub fn concat_ops(parts: &[&[OpRef]]) -> Ops {
    let mut v: Vec<OpRef> = Vec::with_capacity(parts.iter().map(|p| p.len()).sum());
    for p in parts {
        v.extend(p.iter().cloned());
    }
    Ops::from(v)
}

struct Burst {
    operations: Ops,
    metadata: Vec<(&'static str, i64)>,
    gauge: i64,
    replaces_base: bool,
}

impl Engine {
    pub fn play_card(&mut self, hand_index: i64, mode_id_in: &str) {
        let cp = self.current_player();
        if hand_index < 0 || hand_index as usize >= self.p(cp).hand.len() {
            illegal!("Hand index is out of range");
        }
        let hi = hand_index as usize;
        let card = self.p(cp).hand[hi].definition;
        let mode_id: Str = if mode_id_in.is_empty() { "normal".into() } else { Str::owned(mode_id_in) };
        let modes = rb().modes_for(card.card_id);
        let mut mode_def: Option<&'static PlayModeDefinition> = None;
        if &*mode_id != "normal" {
            if modes.is_empty() {
                illegal!("Card {} has no play modes; cannot use mode {:?}", card.card_id, mode_id);
            }
            mode_def = modes.iter().find(|m| m.mode_id == mode_id);
            if mode_def.is_none() {
                illegal!("Unknown play mode {:?} for card {}", mode_id, card.card_id);
            }
        }
        if !self.is_mode_playable(cp, hi, mode_def) {
            illegal!("Play mode {:?} is not currently playable", mode_id);
        }
        let hand_card = self.p(cp).hand[hi].clone();
        let play_cost = match mode_def {
            Some(m) => m.cost,
            None => hand_card.current_cost(),
        };
        let hand_entity_id = hand_card.entity_id;
        let hand_origin = hand_card.origin;
        let hand_source_origin = hand_card.source_origin;
        let hand_spellboost_count = hand_card.spellboost_count;
        let hand_current_cost = hand_card.current_cost();
        let suppress_fanfare = self.player_has_emblem_passive(cp, EmblemPassive::SuppressFollowerFanfare);
        let suppress_enhance =
            mode_def.map_or(false, |m| m.is_enhance()) && self.player_has_emblem_passive(cp, EmblemPassive::SuppressFollowerEnhance);
        let auto_evolve = self.player_has_emblem_passive(cp, EmblemPassive::AutoEvolvePlayedFollowers);
        let fused_material_ids = hand_card.fused_material_ids.clone();
        let fusion_materials = self.fusion_material_records(cp, &fused_material_ids);
        let burst_gauge = hand_card.union_burst_gauge(self.p(cp).turns_started);
        let mut active: Vec<&UnionBurstDefinition> =
            rb().union_bursts_for(card.card_id).iter().filter(|d| burst_gauge >= d.threshold()).collect();
        let replacing: Vec<i64> = active.iter().filter(|d| d.replace_lower_bursts).map(|d| d.threshold()).collect();
        if let Some(&rt) = replacing.iter().max() {
            active.retain(|d| d.threshold() >= rt);
        }
        let burst = Burst {
            operations: Ops::from(active.iter().flat_map(|d| d.operations.iter().cloned()).collect::<Vec<_>>()),
            metadata: active.iter().map(|d| (d.kind.as_str(), d.threshold())).collect(),
            gauge: burst_gauge,
            replaces_base: active.iter().any(|d| d.replace_base_operations),
        };

        let p = self.pm(cp);
        p.cards_used_this_turn.push(card);
        p.hand.remove(hi);
        p.hand_entity_ids.remove(hi);
        self.commit_extra_pp_for_cost(cp, play_cost);
        self.pm(cp).mana -= play_cost;
        self.record_combo(cp, 1, Some(card.card_id), Some(hand_entity_id), "play");

        if let Some(m) = mode_def {
            if m.is_accelerate() {
                self.play_accelerate(card, hand_entity_id, hand_origin, hand_source_origin, m, fusion_materials, hand_current_cost);
                return;
            }
            if m.is_crystallize() {
                self.play_crystallize(card, hand_entity_id, hand_origin, hand_source_origin, m, &fused_material_ids, hand_current_cost);
                return;
            }
        }
        let plain_or_enhance = mode_def.map_or(true, |m| m.is_enhance());
        if card.is_spell && plain_or_enhance {
            self.play_spell(
                card,
                hand_entity_id,
                hand_origin,
                hand_source_origin,
                hand_spellboost_count,
                hand_current_cost,
                fusion_materials,
                mode_def,
                burst,
            );
            return;
        }
        if card.is_amulet && plain_or_enhance {
            self.play_amulet(card, hand_origin, &fused_material_ids, hand_current_cost, mode_def, burst);
            return;
        }
        // Cygames set 10002 FAQ: Gildaria's Rally 20 Fanfare checks before she enters.
        let gildaria_prior_rally = matches!(card.card_id, GILDARIA_CARD_ID | ANATHEMA_GILDARIA_CARD_ID)
            .then(|| self.p(cp).cooperation);
        let uid = match self.summon_follower_to_board(cp, card, "play", None, hand_origin, hand_source_origin, &fused_material_ids) {
            Some(u) => u,
            None => illegal!("Board is full"),
        };
        for m in &hand_card.stat_modifiers {
            self.find_unit_mut(uid).add_stat_modifier(m.clone());
        }
        self.apply_hand_card_runtime_to_unit(&hand_card, uid);
        let snap = Val::Board(ObjRef::of(self.find_board_entity(Some(uid))));
        let mut ev = GameEvent::new(EventType::CardPlayed, cp);
        ev.source_id = Some(uid);
        ev.metadata = dict! {
            "source" => snap.clone(),
            "mode_id" => Val::Str(mode_id.clone()),
            "card_id" => card.card_id,
            "entity_id" => uid,
            "base_cost" => card.cost,
            "source_cost" => hand_current_cost,
            "cost_changed" => hand_current_cost != card.cost,
        };
        self.emit(ev);
        let u = self.find_unit(uid);
        let origin = u.origin;
        let token = u.definition.is_token() || origin == CardOrigin::Token;
        let mut ev = GameEvent::new(EventType::FollowerSummoned, cp);
        ev.source_id = Some(uid);
        ev.metadata = dict! {
            "source" => snap,
            "card_id" => card.card_id,
            "origin" => origin.as_str(),
            "derived" => origin.is_derived(),
            "token" => token,
            "via" => "play",
            "mode_id" => Val::Str(mode_id.clone()),
        };
        self.emit(ev);
        let mode_operations = mode_def.map_or_else(empty_ops, |m| m.operations.clone());
        let replace_base = mode_def.map_or(false, |m| m.replace_base_operations);
        let has_fanfare = !suppress_fanfare
            && !replace_base
            && !burst.replaces_base
            && !self.fanfare_operations(uid).is_empty();
        let entry_listeners = if has_fanfare {
            self.defer_opposing_board_entry_listeners()
        } else {
            None
        };
        let ajura_crest = if has_fanfare && card.card_id == AJURA_CARD_ID {
            self.defer_ajura_entry_crest(cp)
        } else {
            None
        };
        self.resolve_event_queue();
        if self.state.pending_choice.is_some() {
            self.suspended_action = Some("play_follower");
            let mut state = dict! {
                "unit_id" => uid,
                "mode_operations" => Val::Ops(mode_operations),
                "replace_base_operations" => replace_base,
                "burst_operations" => Val::Ops(burst.operations.clone()),
                "burst_metadata" => burst_meta_val(&burst.metadata),
                "burst_gauge" => burst.gauge,
                "burst_replaces_base_operations" => burst.replaces_base,
                "source_spellboost_count" => hand_spellboost_count,
                "source_cost" => hand_current_cost,
                "suppress_fanfare" => suppress_fanfare,
                "suppress_enhance" => suppress_enhance,
                "auto_evolve" => auto_evolve,
            };
            if let Some(event) = entry_listeners {
                state.set("entry_listeners", Val::Event(event));
            }
            if let Some(event) = ajura_crest {
                state.set("ajura_crest", Val::Event(event));
            }
            if let Some(rally) = gildaria_prior_rally {
                state.set("gildaria_prior_rally", rally);
            }
            self.suspended_action_state = Some(state);
            return;
        }
        self.finish_follower_play_with_rally(
            uid,
            mode_operations,
            replace_base,
            burst.operations,
            &burst.metadata,
            burst.gauge,
            burst.replaces_base,
            hand_spellboost_count,
            hand_current_cost,
            suppress_fanfare,
            suppress_enhance,
            auto_evolve,
            gildaria_prior_rally,
            ajura_crest,
        );
        self.suspend_played_entry_listeners(entry_listeners);
    }

    pub fn finish_follower_play_from_state(&mut self, mut s: Dict) {
        let entry_listeners = match s.remove("entry_listeners") {
            Some(Val::Event(event)) => Some(event),
            _ => None,
        };
        let ajura_crest = match s.remove("ajura_crest") {
            Some(Val::Event(event)) => Some(event),
            _ => None,
        };
        let ops = |k: &str| match s.get(k) {
            Some(Val::Ops(o)) => o.clone(),
            _ => empty_ops(),
        };
        let b = |k: &str| s.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
        let meta: Vec<(&'static str, i64)> = match s.get("burst_metadata") {
            Some(Val::List(items)) => items
                .iter()
                .map(|it| match it {
                    Val::List(pair) => {
                        let kind = match &pair[0] {
                            Val::Str(k) => {
                                if &**k == "union_burst" {
                                    "union_burst"
                                } else {
                                    "super_skybound_art"
                                }
                            }
                            _ => unreachable!(),
                        };
                        (kind, pair[1].as_int().unwrap())
                    }
                    _ => unreachable!(),
                })
                .collect(),
            _ => vec![],
        };
        self.finish_follower_play_with_rally(
            s.int("unit_id").unwrap(),
            ops("mode_operations"),
            b("replace_base_operations"),
            ops("burst_operations"),
            &meta,
            s.int("burst_gauge").unwrap_or(0),
            b("burst_replaces_base_operations"),
            s.int("source_spellboost_count").unwrap_or(0),
            s.int("source_cost").unwrap_or(0),
            b("suppress_fanfare"),
            b("suppress_enhance"),
            b("auto_evolve"),
            s.int("gildaria_prior_rally"),
            ajura_crest,
        );
        self.suspend_played_entry_listeners(entry_listeners);
    }

    fn suspend_played_entry_listeners(&mut self, event: Option<Box<GameEvent>>) {
        if let Some(event) = event {
            // Action resumption waits for the Fanfare's choices and drains its events first.
            self.suspended_action = Some("play_follower_entry_listeners");
            self.suspended_action_state = Some(dict! {"event" => Val::Event(event)});
        }
    }

    fn supremacy_play_ops(&self, controller: i64, base: &Ops) -> Ops {
        // Capture the FAQ predicate before the draw, without reordering the refund.
        let mut seen = std::collections::HashSet::new();
        let singleton = self
            .p(controller)
            .deck
            .iter()
            .all(|entry| seen.insert(entry.card.card_id));
        let mut ops = base.to_vec();
        for op in &mut ops {
            if op.kind != EffectKind::RestoreMana
                || !matches!(op.conditions.as_slice(), [c] if c.ctype == ConditionType::ControllerDeckHasNoDuplicates)
            {
                continue;
            }
            let mut checked_op = (**op).clone();
            let predicate = &mut checked_op.conditions[0];
            predicate.ctype = if singleton {
                ConditionType::Always
            } else {
                ConditionType::Any
            };
            predicate.conditions.clear(); // An empty Any is false.
            *op = OpRef::new(checked_op);
        }
        Ops::from(ops)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finish_follower_play(
        &mut self,
        unit_id: i64,
        mode_operations: Ops,
        replace_base_operations: bool,
        burst_operations: Ops,
        burst_metadata: &[(&'static str, i64)],
        burst_gauge: i64,
        burst_replaces_base_operations: bool,
        source_spellboost_count: i64,
        source_cost: i64,
        suppress_fanfare: bool,
        suppress_enhance: bool,
        auto_evolve: bool,
    ) {
        self.finish_follower_play_with_rally(
            unit_id,
            mode_operations,
            replace_base_operations,
            burst_operations,
            burst_metadata,
            burst_gauge,
            burst_replaces_base_operations,
            source_spellboost_count,
            source_cost,
            suppress_fanfare,
            suppress_enhance,
            auto_evolve,
            None,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_follower_play_with_rally(
        &mut self,
        unit_id: i64,
        mode_operations: Ops,
        replace_base_operations: bool,
        burst_operations: Ops,
        burst_metadata: &[(&'static str, i64)],
        burst_gauge: i64,
        burst_replaces_base_operations: bool,
        source_spellboost_count: i64,
        source_cost: i64,
        suppress_fanfare: bool,
        suppress_enhance: bool,
        auto_evolve: bool,
        gildaria_prior_rally: Option<i64>,
        ajura_crest: Option<Box<GameEvent>>,
    ) {
        let e = match self.try_find_board_entity(unit_id) {
            Some(e) => e,
            None => return,
        };
        if !e.is_unit() {
            return;
        }
        let def = e.definition();
        let fanfare: Ops = if suppress_fanfare { empty_ops() } else { self.fanfare_operations(unit_id) };
        let cp = self.current_player();
        for (kind, threshold) in burst_metadata {
            let snap = Val::Board(ObjRef::of(self.find_board_entity(Some(unit_id))));
            let mut ev = GameEvent::new(EventType::UnionBurstActivated, cp);
            ev.source_id = Some(unit_id);
            ev.amount = burst_gauge;
            ev.metadata = dict! {
                "source" => snap,
                "card_id" => def.card_id,
                "kind" => *kind,
                "threshold" => *threshold,
                "gauge" => burst_gauge,
            };
            self.emit(ev);
        }
        let base: Ops = if replace_base_operations || burst_replaces_base_operations { empty_ops() } else { fanfare };
        let eff_mode: Ops = if suppress_enhance { empty_ops() } else { mode_operations };
        let mut parts: Vec<OpRef> = base.to_vec();
        if let Some(rally) = gildaria_prior_rally.filter(|_| def.card_id == GILDARIA_CARD_ID) {
            for op in &mut parts {
                if op.kind != EffectKind::SuperEvolveUnit || op.target != TargetKind::SelfTarget {
                    continue;
                }
                let [condition] = op.conditions.as_slice() else { continue };
                if condition.ctype != ConditionType::ControllerCooperationAtLeast || condition.value != 20 {
                    continue;
                }
                // Resolve just this predicate; keep the original frame and operation order.
                let mut checked_op = (**op).clone();
                let predicate = &mut checked_op.conditions[0];
                predicate.ctype = if rally >= condition.value { ConditionType::Always } else { ConditionType::Any };
                predicate.conditions.clear(); // An empty Any is false.
                *op = OpRef::new(checked_op);
            }
        }
        // Private exact-print trial: only the crest-and-evolve Fanfare uses pre-entry Rally.
        if let Some(rally) = gildaria_prior_rally.filter(|_| def.card_id == ANATHEMA_GILDARIA_CARD_ID) {
            for op in &mut parts {
                let [condition] = op.conditions.as_slice() else { continue };
                let [crest, evolve] = op.then_operations.as_ref() else { continue };
                if op.kind != EffectKind::Conditional
                    || condition.ctype != ConditionType::ControllerCooperationAtLeast
                    || condition.value != 20
                    || crest.kind != EffectKind::GainEmblem
                    || evolve.kind != EffectKind::EvolveUnit
                    || evolve.target != TargetKind::SelfTarget
                {
                    continue;
                }
                let mut checked = (**op).clone();
                let predicate = &mut checked.conditions[0];
                predicate.ctype = if rally >= 20 { ConditionType::Always } else { ConditionType::Any };
                predicate.conditions.clear();
                *op = OpRef::new(checked);
            }
        }
        parts.extend(burst_operations.iter().cloned());
        parts.extend(eff_mode.iter().cloned());
        if auto_evolve {
            parts.push(OpRef::new(Op::new(EffectKind::EvolveUnit, TargetKind::SelfTarget)));
        }
        if !parts.is_empty() {
            let mut label = "入场曲";
            if !burst_operations.is_empty() {
                label = "入场曲/奥义";
            }
            if !eff_mode.is_empty() && (!base.is_empty() || !burst_operations.is_empty()) {
                label = "入场曲/强化";
            } else if !eff_mode.is_empty() {
                label = "强化";
            }
            let fi = self.queue_effects(
                def,
                Some(unit_id),
                Ops::from(parts),
                cp,
                label,
                StartOpts {
                    source_spellboost_count,
                    source_cost: Some(source_cost),
                    ..Default::default()
                },
            );
            if let Some(event) = ajura_crest {
                let frame = &mut self.state.effect_stack[fi];
                frame.decision_meta.set("ajura_crest", Val::Event(event));
                frame.decision_meta.set("ajura_pings", Val::List(vec![]));
            }
            self.continue_effects();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn play_spell(
        &mut self,
        card: Card,
        source_entity_id: i64,
        origin: CardOrigin,
        source_origin: Option<CardOrigin>,
        source_spellboost_count: i64,
        source_cost: i64,
        fusion_materials: Vec<FusionMaterial>,
        mode_def: Option<&'static PlayModeDefinition>,
        burst: Burst,
    ) {
        let cp = self.current_player();
        // The FAQ counts Faith at play, before Abyss's own Fiend can advance it.
        let abyss_play_faith = (card.card_id == RUNE_ABYSS_CARD_ID).then(|| {
            self.p(cp)
                .faiths
                .iter()
                .find(|f| &**f.faith_id() == "eld_crystals")
                .map_or(0, |f| f.value)
        });
        let mut md = dict! {
            "card_id" => card.card_id,
            "card" => Val::Card(card),
            "base_cost" => card.cost,
            "source_cost" => source_cost,
            "cost_changed" => source_cost != card.cost,
        };
        if let Some(m) = mode_def {
            md.set("mode_id", Val::Str(m.mode_id.clone()));
        }
        let mut ev = GameEvent::new(EventType::CardPlayed, cp);
        ev.source_id = Some(source_entity_id);
        ev.metadata = md;
        self.emit(ev);
        let base_ops = rb().operations_for(card.card_id, Trigger::Play);
        let base_ops = if card.card_id == SUPREMACY_CARD_ID {
            self.supremacy_play_ops(cp, base_ops)
        } else {
            base_ops.clone()
        };
        let mode_ops = mode_def.map_or_else(empty_ops, |m| m.operations.clone());
        let resolved_base =
            if burst.replaces_base || mode_def.map_or(false, |m| m.replace_base_operations) { empty_ops() } else { base_ops };
        let ops = concat_ops(&[&resolved_base, &burst.operations, &mode_ops]);
        self.emit_union_burst_activations(card, source_entity_id, Val::Card(card), &burst.metadata, burst.gauge);
        let label = if !burst.operations.is_empty() && mode_def.is_some() {
            "法术/奥义/强化"
        } else if !burst.operations.is_empty() {
            "法术/奥义"
        } else if mode_def.is_some() {
            "法术/强化"
        } else {
            "法术"
        };
        let fi = self.queue_effects(
            card,
            None,
            ops,
            cp,
            label,
            StartOpts {
                move_source_to_graveyard: true,
                fusion_materials: Some(fusion_materials),
                source_spellboost_count,
                source_cost: Some(source_cost),
                ..Default::default()
            },
        );
        let f = &mut self.state.effect_stack[fi];
        f.hand_source_entity_id = Some(source_entity_id);
        f.hand_source_origin = Some(origin);
        f.hand_source_origin_parent = source_origin;
        if let Some(faith) = abyss_play_faith {
            f.decision_meta.set(RUNE_ABYSS_PLAY_FAITH, faith);
        }
        self.continue_effects();
        self.spellboost_pending = Some(1);
        self.pending_spellboost_player = cp;
        self.pending_spellboost_source_card_id = card.card_id;
        self.pending_spellboost_source_entity_id = Some(source_entity_id);
        self.try_spellboost_hand();
    }

    fn play_amulet(
        &mut self,
        card: Card,
        origin: CardOrigin,
        fused_material_ids: &[i64],
        source_cost: i64,
        mode_def: Option<&'static PlayModeDefinition>,
        burst: Burst,
    ) {
        let cp = self.current_player();
        let eid = self.state.allocate_entity_id();
        let mut a = Amulet::new(card, eid, origin).with_oid(self.new_oid());
        a.countdown = rb().countdown_for(card.card_id);
        a.entered_turn = self.turn();
        a.fused_material_ids = fused_material_ids.to_vec();
        self.pm(cp).board.push(BoardCard::Amulet(a));
        let snap = Val::Board(ObjRef::of(self.find_board_entity(Some(eid))));
        let mut played = dict! {
            "card_id" => card.card_id,
            "source" => snap.clone(),
            "base_cost" => card.cost,
            "source_cost" => source_cost,
            "cost_changed" => source_cost != card.cost,
        };
        let mut entered = dict! {"source" => snap.clone()};
        if let Some(m) = mode_def {
            played.set("mode_id", Val::Str(m.mode_id.clone()));
            entered.set("mode_id", Val::Str(m.mode_id.clone()));
        }
        let mut ev = GameEvent::new(EventType::CardPlayed, cp);
        ev.source_id = Some(eid);
        ev.metadata = played;
        self.emit(ev);
        let mut ev = GameEvent::new(EventType::AmuletEntered, cp);
        ev.source_id = Some(eid);
        ev.metadata = entered;
        self.emit(ev);
        self.initialize_earth_sigil(eid, cp);
        let base_ops = rb().operations_for(card.card_id, Trigger::Play).clone();
        let mode_ops = mode_def.map_or_else(empty_ops, |m| m.operations.clone());
        let resolved_base =
            if burst.replaces_base || mode_def.map_or(false, |m| m.replace_base_operations) { empty_ops() } else { base_ops };
        let ops = concat_ops(&[&resolved_base, &burst.operations, &mode_ops]);
        let source_val = match self.try_find_board_entity(eid) {
            Some(e) => Val::Board(ObjRef::of(&e)),
            None => snap,
        };
        self.emit_union_burst_activations(card, eid, source_val, &burst.metadata, burst.gauge);
        let label = if !burst.operations.is_empty() && mode_def.is_some() {
            "入场曲/奥义/强化"
        } else if !burst.operations.is_empty() {
            "入场曲/奥义"
        } else if mode_def.is_some() {
            "入场曲/强化"
        } else {
            "入场曲"
        };
        self.start_effects(card, Some(eid), ops, cp, label, StartOpts { source_cost: Some(source_cost), ..Default::default() });
    }

    fn emit_union_burst_activations(
        &mut self,
        card: Card,
        source_entity_id: i64,
        source: Val,
        meta: &[(&'static str, i64)],
        gauge: i64,
    ) {
        let cp = self.current_player();
        for (kind, threshold) in meta {
            let mut ev = GameEvent::new(EventType::UnionBurstActivated, cp);
            ev.source_id = Some(source_entity_id);
            ev.amount = gauge;
            ev.metadata = dict! {
                "source" => source.clone(),
                "card_id" => card.card_id,
                "kind" => *kind,
                "threshold" => *threshold,
                "gauge" => gauge,
            };
            self.emit(ev);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn play_accelerate(
        &mut self,
        card: Card,
        source_entity_id: i64,
        origin: CardOrigin,
        source_origin: Option<CardOrigin>,
        mode_def: &'static PlayModeDefinition,
        fusion_materials: Vec<FusionMaterial>,
        source_cost: i64,
    ) {
        let cp = self.current_player();
        let mut ev = GameEvent::new(EventType::CardPlayed, cp);
        ev.source_id = Some(source_entity_id);
        ev.metadata = dict! {
            "card_id" => card.card_id,
            "card" => Val::Card(card),
            "mode_id" => Val::Str(mode_def.mode_id.clone()),
            "base_cost" => card.cost,
            "source_cost" => source_cost,
            "cost_changed" => source_cost != card.cost,
        };
        self.emit_with_played_original_cost(ev, Some(mode_def.cost));
        let fi = self.queue_effects(
            card,
            None,
            mode_def.operations.clone(),
            cp,
            "激奏",
            StartOpts { move_source_to_graveyard: true, fusion_materials: Some(fusion_materials), ..Default::default() },
        );
        let f = &mut self.state.effect_stack[fi];
        f.hand_source_entity_id = Some(source_entity_id);
        f.hand_source_origin = Some(origin);
        f.hand_source_origin_parent = source_origin;
        self.continue_effects();
        self.spellboost_pending = Some(1);
        self.pending_spellboost_player = cp;
        self.pending_spellboost_source_card_id = card.card_id;
        self.pending_spellboost_source_entity_id = Some(source_entity_id);
        self.try_spellboost_hand();
    }

    #[allow(clippy::too_many_arguments)]
    fn play_crystallize(
        &mut self,
        card: Card,
        source_entity_id: i64,
        origin: CardOrigin,
        source_origin: Option<CardOrigin>,
        mode_def: &'static PlayModeDefinition,
        fused_material_ids: &[i64],
        source_cost: i64,
    ) {
        let cp = self.current_player();
        let mut a = Amulet::new(card, source_entity_id, origin).with_oid(self.new_oid());
        a.countdown = mode_def.countdown;
        a.play_mode_id = Some(mode_def.mode_id.clone());
        a.entered_turn = self.turn();
        a.source_origin = source_origin;
        a.fused_material_ids = fused_material_ids.to_vec();
        self.pm(cp).board.push(BoardCard::Amulet(a));
        let snap = Val::Board(ObjRef::of(self.find_board_entity(Some(source_entity_id))));
        let mut ev = GameEvent::new(EventType::CardPlayed, cp);
        ev.source_id = Some(source_entity_id);
        ev.metadata = dict! {
            "card_id" => card.card_id,
            "source" => snap.clone(),
            "mode_id" => Val::Str(mode_def.mode_id.clone()),
            "base_cost" => card.cost,
            "source_cost" => source_cost,
            "cost_changed" => source_cost != card.cost,
        };
        self.emit(ev);
        let mut ev = GameEvent::new(EventType::AmuletEntered, cp);
        ev.source_id = Some(source_entity_id);
        ev.metadata = dict! {"source" => snap};
        self.emit(ev);
        self.initialize_earth_sigil(source_entity_id, cp);
        self.start_effects(card, Some(source_entity_id), mode_def.operations.clone(), cp, "结晶", StartOpts::default());
    }

    pub fn start_effects(
        &mut self,
        card: Card,
        source_entity_id: Option<i64>,
        operations: Ops,
        controller: i64,
        label: &str,
        opts: StartOpts,
    ) {
        self.queue_effects(card, source_entity_id, operations, controller, label, opts);
        self.continue_effects();
    }

    /// Returns the index of the pushed frame in `state.effect_stack`.
    pub fn queue_effects(
        &mut self,
        card: Card,
        source_entity_id: Option<i64>,
        operations: Ops,
        controller: i64,
        label: &str,
        opts: StartOpts,
    ) -> usize {
        let fusion_materials = match opts.fusion_materials {
            Some(f) => f,
            None => {
                let mut fm = vec![];
                if let Some(sid) = source_entity_id {
                    if let Some(src) = self.try_find_board_entity(sid) {
                        if !src.fused_material_ids().is_empty() {
                            let ids = src.fused_material_ids().clone();
                            let owner = self.entity_owner(sid);
                            fm = self.fusion_material_records(owner, &ids);
                        }
                    }
                }
                fm
            }
        };
        let mut f = EffectFrame::new(controller, card, source_entity_id, operations);
        f.source_snapshot = opts.source_snapshot;
        f.source_spellboost_count = opts.source_spellboost_count;
        f.source_cost = opts.source_cost.unwrap_or(card.cost);
        f.fusion_materials = fusion_materials;
        f.label = Str::owned(label);
        f.move_source_to_graveyard = opts.move_source_to_graveyard;
        f.attack_target_entity_id = opts.attack_target_entity_id;
        f.fid = self.next_fid;
        self.next_fid += 1;
        self.state.effect_stack.push(f);
        self.state.effect_stack.len() - 1
    }

    pub fn queue_effects_from_frame(
        &mut self,
        parent: &EffectFrame,
        operations: Ops,
        label: &str,
        distributed_value: Option<i64>,
    ) -> usize {
        let ci = self.queue_effects(
            parent.source_card,
            parent.source_entity_id,
            operations,
            parent.controller,
            label,
            StartOpts {
                fusion_materials: Some(parent.fusion_materials.clone()),
                source_snapshot: parent.source_snapshot.clone(),
                source_spellboost_count: parent.source_spellboost_count,
                source_cost: Some(parent.source_cost),
                ..Default::default()
            },
        );
        let c = &mut self.state.effect_stack[ci];
        c.listener_activation_owner = parent.listener_activation_owner;
        c.listener_activation_zone = parent.listener_activation_zone.clone();
        c.listener_activation_entity_id = parent.listener_activation_entity_id;
        c.listener_activation_card_id = parent.listener_activation_card_id;
        c.listener_activation_definition_index = parent.listener_activation_definition_index;
        c.listener_activation_count = parent.listener_activation_count;
        c.event_source_entity_id = parent.event_source_entity_id;
        c.event_source_base_cost = parent.event_source_base_cost;
        c.event_board_cost_match = parent.event_board_cost_match;
        c.attack_target_entity_id = parent.attack_target_entity_id;
        c.distributed_value = distributed_value.unwrap_or(parent.distributed_value);
        let keys: Vec<Str> =
            parent.target_bindings.iter().filter(|(_, ids)| !ids.is_empty()).map(|(k, _)| k.clone()).collect();
        c.target_bindings = parent.target_bindings.iter().filter(|(k, _)| keys.contains(k)).cloned().collect();
        c.target_binding_operations = keys
            .iter()
            .map(|k| match parent.target_binding_operations.iter().find(|(kk, _)| kk == k) {
                Some(x) => x.clone(),
                None => crate::internal!("KeyError target_binding_operations {k}"),
            })
            .collect();
        c.target_binding_snapshots = keys
            .iter()
            .map(|k| match parent.target_binding_snapshots.iter().find(|(kk, _)| kk == k) {
                Some(x) => x.clone(),
                None => crate::internal!("KeyError target_binding_snapshots {k}"),
            })
            .collect();
        ci
    }
}

pub fn burst_meta_val(meta: &[(&'static str, i64)]) -> Val {
    Val::List(meta.iter().map(|(k, t)| Val::List(vec![Val::s(k), Val::Int(*t)])).collect())
}
