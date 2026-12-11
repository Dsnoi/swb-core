//! Loads the rule bundle (`data/bundle.json`): card definitions plus structured rule trees.

use std::collections::HashMap as StdHashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Multiply-shift hasher for small integer keys (card ids, triggers, emblem ids).
#[derive(Default, Clone, Copy)]
pub struct IdHasher(u64);

impl Hasher for IdHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ b as u64).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.write_u64(i as u64)
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.write_u64(i as u64)
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    #[inline]
    fn write_i64(&mut self, i: i64) {
        self.write_u64(i as u64)
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64)
    }
    #[inline]
    fn write_isize(&mut self, i: isize) {
        self.write_u64(i as u64)
    }
}

pub type HashMap<K, V> = StdHashMap<K, V, BuildHasherDefault<IdHasher>>;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::kw::{self, AbilityKeyword, Rt, RtMask};
use crate::types::*;

/// `CardDefinition` plus precomputed lookups.
#[derive(Debug)]
pub struct CardDef {
    pub card_id: i64,
    pub card_set_id: i64,
    pub class_id: i64,
    pub class_name: Str,
    pub name: Str,
    pub cost: i64,
    pub card_type: Str,
    pub attack: Option<i64>,
    pub life: Option<i64>,
    /// Raw printed keywords, sorted (as in the fingerprint).
    pub keywords: Vec<Str>,
    pub support_level: Str,
    pub is_collectible: bool,
    pub fanfare_effects: Vec<(Str, i64, i64)>,
    pub ability_keywords: Vec<Str>,
    pub tribe_id: i64,
    pub tribe_name: Str,
    // ---- derived
    /// `card.abilities` as a bitmask of `AbilityKeyword`.
    pub abilities: u64,
    /// `original_keywords` (normalized printed keywords), sorted, deduped.
    pub orig_kw: Vec<&'static str>,
    pub orig_rt: RtMask,
    pub is_follower: bool,
    pub is_amulet: bool,
    pub is_spell: bool,
    /// Dense index in `Bundle::cards`.
    pub index: u32,
    pub has_listeners: bool,
    listener_event_words: [u64; LISTENER_EVENT_WORDS],
    pub sb_reduction: i64,
    pub cannot_play: bool,
}

const LISTENER_EVENT_WORDS: usize = EventType::ALL.len().div_ceil(64);

pub type Card = &'static CardDef;

impl CardDef {
    #[inline]
    pub(crate) fn listens_to(&self, event: EventType) -> bool {
        let i = event as usize;
        (self.listener_event_words[i / 64] >> (i % 64)) & 1 != 0
    }
    #[inline]
    pub fn has_ability(&self, k: AbilityKeyword) -> bool {
        self.abilities & k.bit() != 0
    }
    /// `normalize_keyword_name(kw) in original_keywords`
    pub fn orig_has(&self, normalized: &str) -> bool {
        if let Some(rt) = Rt::from_str_opt(normalized) {
            return self.orig_rt & rt.bit() != 0;
        }
        self.orig_kw.binary_search(&normalized).is_ok()
    }
    pub fn is_token(&self) -> bool {
        self.card_set_id == 90000
    }
}

#[derive(Deserialize)]
struct RawCard {
    card_id: i64,
    card_set_id: i64,
    class_id: i64,
    class_name: Str,
    name: Str,
    cost: i64,
    card_type: Str,
    attack: Option<i64>,
    life: Option<i64>,
    keywords: Vec<Str>,
    support_level: Str,
    is_collectible: bool,
    fanfare_effects: Vec<(Str, i64, i64)>,
    ability_keywords: Vec<Str>,
    abilities: Vec<Str>,
    tribe_id: i64,
    tribe_name: Str,
}

#[derive(Deserialize)]
struct RawRule {
    card_id: i64,
    trigger: Trigger,
    operations: Ops,
}

#[derive(Deserialize)]
struct RawBundle {
    format: String,
    upstream_commit: String,
    rules_sha256: String,
    cards: Vec<RawCard>,
    rules: Vec<RawRule>,
    countdowns: Vec<(i64, i64)>,
    passives: Vec<(i64, Vec<CardPassive>)>,
    play_modes: Vec<(i64, Vec<PlayModeDefinition>)>,
    emblem_defs: Vec<(String, EmblemDefinition)>,
    fusion_defs: Vec<(i64, FusionDefinition)>,
    invocation_defs: Vec<(i64, InvocationDefinition)>,
    activation_defs: Vec<(i64, ActivationDefinition)>,
    faith_defs: Vec<(i64, FaithDefinition)>,
    union_burst_defs: Vec<(i64, Vec<UnionBurstDefinition>)>,
    listener_defs: Vec<(i64, Vec<CardListenerDefinition>)>,
    intrinsic_keyword_defs: Vec<(i64, Vec<String>)>,
    vanilla_card_ids: Vec<i64>,
}

pub struct Bundle {
    pub format: String,
    pub upstream_commit: String,
    pub rules_sha256: String,
    pub cards: Vec<CardDef>,
    pub card_index: HashMap<i64, u32>,
    /// `RuleBook._rules`, in insertion order per (card, trigger).
    pub rules: HashMap<(i64, Trigger), Ops>,
    pub countdowns: HashMap<i64, i64>,
    pub passives: HashMap<i64, Vec<CardPassive>>,
    pub play_modes: HashMap<i64, Vec<PlayModeDefinition>>,
    pub emblem_defs: HashMap<Str, &'static EmblemDefinition>,
    /// emblem ids sorted (for `_v2_emblem_index`) and in insertion order.
    pub emblem_order: Vec<Str>,
    pub fusion_defs: HashMap<i64, FusionDefinition>,
    pub invocation_defs: HashMap<i64, InvocationDefinition>,
    pub activation_defs: HashMap<i64, ActivationDefinition>,
    pub faith_defs: HashMap<i64, &'static FaithDefinition>,
    pub union_burst_defs: HashMap<i64, Vec<UnionBurstDefinition>>,
    pub listener_defs: HashMap<i64, Vec<&'static CardListenerDefinition>>,
    listener_events: [bool; EventType::ALL.len()],
    pub intrinsic_keyword_defs: HashMap<i64, Vec<Str>>,
    pub vanilla_card_ids: Vec<i64>,
    empty: Ops,
}

static BUNDLE: OnceLock<Bundle> = OnceLock::new();

pub fn bundle() -> &'static Bundle {
    BUNDLE.get().expect("swb-core bundle not loaded; call load_bundle(path) first")
}

pub fn is_loaded() -> bool {
    BUNDLE.get().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imari_fanfare_leaves_nonmatching_rules_untouched() {
        let mut discard = Op::new(EffectKind::Discard, TargetKind::OwnHand);
        discard.requires_target = true;
        let mut draw = Op::new(EffectKind::DrawFiltered, TargetKind::OwnLeader);
        draw.amount = 1;
        draw.deck_filter = Some(DeckFilter::default());
        let mut different_selector = discard.clone();
        different_selector.hand_filter = Some(HandFilter::default());
        let mut cost_filtered = draw.clone();
        cost_filtered.deck_filter.as_mut().unwrap().cost_min = Some(1);
        let mut already_filtered = draw.clone();
        already_filtered.deck_filter.as_mut().unwrap().card_type = Some(SPELL_TYPE.into());
        for (card_id, trigger, selector, draw) in [
            (10574120, Trigger::SuperEvolve, discard.clone(), draw.clone()),
            (10571120, Trigger::Fanfare, discard.clone(), draw.clone()),
            (10574120, Trigger::Fanfare, different_selector, draw),
            (10574120, Trigger::Fanfare, discard.clone(), cost_filtered),
            (10574120, Trigger::Fanfare, discard, already_filtered),
        ] {
            let operations = Ops::from(vec![OpRef::new(selector), OpRef::new(draw)]);
            let actual = normalize_rule(RawRule { card_id, trigger, operations: operations.clone() });
            assert_eq!(actual, operations, "{card_id} {trigger:?}");
        }
    }
}

pub fn load_bundle(path: &str) -> Result<&'static Bundle, String> {
    if let Some(b) = BUNDLE.get() {
        return Ok(b);
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let raw: RawBundle = serde_json::from_str(&text).map_err(|e| format!("parse {path}: {e}"))?;
    let b = build(raw)?;
    let _ = BUNDLE.set(b);
    Ok(bundle())
}

const SPELL_TYPE: &str = "法术";

fn normalize_splurge(ops: Ops) -> Ops {
    let [discard, first, second] = &*ops else { return ops };
    let mut required = Op::new(EffectKind::Discard, TargetKind::OwnHand);
    required.requires_target = true;
    let mut hit = Op::new(EffectKind::DamageUnit, TargetKind::RandomEnemyUnit);
    hit.amount = 3;
    if **discard != required || **first != hit || **second != hit {
        return ops;
    }
    required.hand_filter = Some(HandFilter {
        card_type: Some(SPELL_TYPE.into()),
        ..HandFilter::default()
    });
    Ops::from(vec![OpRef::new(required), first.clone(), second.clone()])
}

fn normalize_noble(ops: Ops) -> Ops {
    let [discard, branch] = &*ops else { return ops };
    let mut required = Op::new(EffectKind::Discard, TargetKind::OwnHand);
    required.requires_target = true;
    required.target_key = Some("altruistic_aristocrat_discard".into());
    let spell_selected = Condition {
        ctype: ConditionType::TargetCardTypeIs,
        value: 0,
        card_type: Some(SPELL_TYPE.into()),
        keyword: None,
        board_filter: None,
        card_filter: None,
        conditions: vec![],
        left: None,
        right: None,
        operator: None,
    };
    let mut heal = Op::new(EffectKind::HealLeader, TargetKind::OwnLeader);
    heal.amount = 3;
    let mut replacement = heal.clone();
    replacement.amount = 6;
    let mut printed = Op::new(EffectKind::Conditional, TargetKind::OwnLeader);
    printed.condition_target_key = required.target_key.clone();
    printed.conditions.push(spell_selected.clone());
    printed.then_operations = Ops::from(vec![OpRef::new(replacement)]);
    printed.else_operations = Ops::from(vec![OpRef::new(heal)]);
    if **discard != required || **branch != printed {
        return ops;
    }
    // Without a remaining hand card, only the independent three-heal sentence applies.
    let mut has_hand = Op::new(EffectKind::Conditional, TargetKind::OwnLeader);
    has_hand.conditions.push(Condition {
        ctype: ConditionType::ControllerHandCountAtLeast,
        value: 1,
        card_type: None,
        ..spell_selected
    });
    has_hand.else_operations = branch.else_operations.clone();
    has_hand.then_operations = ops;
    Ops::from(vec![OpRef::new(has_hand)])
}

fn normalize_roar(ops: Ops) -> Ops {
    let [op] = &*ops else { return ops };
    let expression = |etype| ValueExpression {
        etype,
        value: 0,
        values: vec![],
        card_filter: None,
        board_filter: None,
        binding_key: None,
    };
    let mut amount = expression(ExprType::Add);
    amount.values = vec![expression(ExprType::ControllerBoardCount), expression(ExprType::OpponentBoardCount)];
    let mut damage = Op::new(EffectKind::DamageUnit, TargetKind::AllUnits);
    damage.amount_expr = Some(amount.clone());
    if **op != damage {
        return ops;
    }
    // Roar counts followers, not every card occupying a board slot.
    for count in &mut amount.values {
        count.board_filter = Some(BoardFilter {
            card_type: Some("\u{968f}\u{4ece}".into()),
            ..BoardFilter::default()
        });
    }
    damage.amount_expr = Some(amount);
    Ops::from(vec![OpRef::new(damage)])
}

fn normalize_imari_fanfare(ops: Ops) -> Ops {
    let [discard, draw] = &*ops else { return ops };
    let mut required = Op::new(EffectKind::Discard, TargetKind::OwnHand);
    required.requires_target = true;
    let mut printed = Op::new(EffectKind::DrawFiltered, TargetKind::OwnLeader);
    printed.amount = 1;
    printed.deck_filter = Some(DeckFilter::default());
    if **discard != required || **draw != printed {
        return ops;
    }
    // The archived Fanfare omits the printed spell restriction.
    let mut corrected = (**draw).clone();
    corrected.deck_filter.as_mut().unwrap().card_type = Some(SPELL_TYPE.into());
    Ops::from(vec![discard.clone(), OpRef::new(corrected)])
}

fn normalize_rule(r: RawRule) -> Ops {
    match (r.card_id, r.trigger) {
        (10521310, Trigger::Play) => return normalize_splurge(r.operations),
        (10521110, Trigger::Fanfare) => return normalize_noble(r.operations),
        (10542310, Trigger::Play) => return normalize_roar(r.operations),
        (10574120, Trigger::Fanfare) => return normalize_imari_fanfare(r.operations),
        _ => {}
    }
    if (r.card_id, r.trigger) == (10703210, Trigger::Activate) {
        let mut select = Op::new(EffectKind::SelectTargets, TargetKind::OwnHand);
        select.target_key = Some("babelon_discard".into());
        select.requires_target = true;
        let mut discard = Op::new(EffectKind::Discard, TargetKind::PreviousTarget);
        discard.target_key = select.target_key.clone();
        let mut increase = Op::new(EffectKind::IncreaseCountdown, TargetKind::SelfTarget);
        increase.amount = 1;
        if let [first, second, third] = &*r.operations {
            if **first == select && **second == discard && **third == increase {
                // Saved-target validation does not admit Discard on hand cards.
                let mut discard = Op::new(EffectKind::Discard, TargetKind::OwnHand);
                discard.requires_target = true;
                return Ops::from(vec![OpRef::new(discard), third.clone()]);
            }
        }
        return r.operations;
    }
    let chosen_ally_follow_up = match (r.card_id, r.trigger) {
        (10753110, Trigger::SuperEvolve) => Some((EffectKind::Destroy, TargetKind::RandomEnemyUnit, "bones_selected_ally")),
        (10653110, Trigger::Fanfare) => Some((EffectKind::EvolveUnit, TargetKind::SelfTarget, "destroyer_selected_ally")),
        _ => None,
    };
    if let Some((kind, target, key)) = chosen_ally_follow_up {
        let mut ally = Op::new(EffectKind::Destroy, TargetKind::OwnUnit);
        ally.exclude_source = true;
        if let [first, second] = &*r.operations {
            if **first == ally && **second == Op::new(kind, target) {
                // Bind the selection before attempting to destroy it.
                ally.target_key = Some(key.into());
                let mut follow_up = Op::new(EffectKind::Conditional, TargetKind::OwnLeader);
                follow_up.condition_target_key = ally.target_key.clone();
                follow_up.then_operations = Ops::from(vec![second.clone()]);
                return Ops::from(vec![OpRef::new(ally), OpRef::new(follow_up)]);
            }
        }
        return r.operations;
    }
    if (r.card_id, r.trigger) == (90051140, Trigger::LastWords) {
        let mut summon = Op::new(EffectKind::Summon, TargetKind::OwnLeader);
        summon.card_id = Some(r.card_id);
        summon.target_key = Some("replacement_zombie".into());
        let mut remove = Op::new(EffectKind::RemoveAllAbilities, TargetKind::PreviousTarget);
        remove.target_key = summon.target_key.clone();
        if let [s, op] = &*r.operations {
            if **s == summon && **op == remove {
                // The exact Zombie text and FAQ remove only Last Words.
                remove.kind = EffectKind::RemoveLastWords;
                return Ops::from(vec![s.clone(), OpRef::new(remove)]);
            }
        }
        return r.operations;
    }
    if (r.card_id, r.trigger) == (10154130, Trigger::Evolve) {
        let mut damage = Op::new(EffectKind::DamageLeader, TargetKind::AllLeaders);
        damage.amount = 3;
        if let [op] = &*r.operations {
            if **op == damage {
                // Aragavy's FAQ settles the owner's lethal before the other hit.
                damage.target = TargetKind::OwnLeader;
                let mut enemy = damage.clone();
                enemy.target = TargetKind::EnemyLeader;
                return Ops::from(vec![OpRef::new(damage), OpRef::new(enemy)]);
            }
        }
        return r.operations;
    }
    if (r.card_id, r.trigger) == (10144110, Trigger::Fanfare) {
        if let [discard, sweep] = &*r.operations {
            if (discard.kind, discard.target) == (EffectKind::Discard, TargetKind::OwnHand)
                && (sweep.kind, sweep.target) == (EffectKind::DamageUnit, TargetKind::AllEnemyUnits)
                && discard.target_key.as_deref() == Some("bandnight_discard")
                && sweep.amount_expr.as_ref().is_some_and(|e| {
                    e.etype == ExprType::BoundCardCost && e.binding_key == discard.target_key
                })
            {
                // The FAQ explicitly resolves a zero sweep when there is nothing to discard.
                let mut zero = (**sweep).clone();
                zero.amount = 0;
                zero.amount_expr = None;
                let mut has_discard = Op::new(EffectKind::Conditional, TargetKind::OwnLeader);
                has_discard.conditions = vec![Condition {
                    ctype: ConditionType::ControllerHandCountAtLeast,
                    value: 1,
                    keyword: None,
                    card_type: None,
                    board_filter: None,
                    card_filter: None,
                    conditions: vec![],
                    left: None,
                    right: None,
                    operator: None,
                }];
                has_discard.then_operations = r.operations.clone();
                has_discard.else_operations = Ops::from(vec![OpRef::new(zero)]);
                return Ops::from(vec![OpRef::new(has_discard)]);
            }
        }
        return r.operations;
    }
    // Set 10001: the ACT destroys its source even when the follow-up has no target.
    let follow_up = match (r.card_id, r.trigger) {
        (10112210, Trigger::Activate) => Some((EffectKind::BuffUnit, TargetKind::OwnUnit)),
        (10113210, Trigger::Activate) => Some((EffectKind::ReturnToHand, TargetKind::OwnBoard)),
        _ => None,
    };
    if let Some(expected) = follow_up {
        if let [destroy, choose] = &*r.operations {
            if destroy.kind == EffectKind::Destroy
                && destroy.target == TargetKind::SelfTarget
                && (choose.kind, choose.target) == expected
                && choose.requires_target
            {
                let mut choose = (**choose).clone();
                choose.requires_target = false;
                return Ops::from(vec![destroy.clone(), OpRef::new(choose)]);
            }
        }
        return r.operations;
    }
    const RIMAGA: i64 = 10214120;
    if (r.card_id, r.trigger) == (RIMAGA, Trigger::SuperEvolve) {
        // Frozen FAQ: the granted ability triggers at either player's turn end.
        if let [select, grant] = &*r.operations {
            if select.kind == EffectKind::SelectTargets
                && grant.kind == EffectKind::GrantTurnEndAbility
                && grant.target == TargetKind::PreviousTarget
                && grant.target_key.as_deref() == Some("lymaga_cursed_followers")
                && grant.target_key == select.target_key
                && grant.turn_end_ability_timing == Some(TurnEndDestroyTiming::OwnerTurn)
            {
                let mut grant = (**grant).clone();
                grant.turn_end_ability_timing = Some(TurnEndDestroyTiming::AnyTurn);
                return Ops::from(vec![select.clone(), OpRef::new(grant)]);
            }
        }
        return r.operations;
    }
    if (r.card_id, r.trigger) == (10723310, Trigger::Play) {
        if let [first, second] = &*r.operations {
            // Caesura's printed Rally sweep adds to the mandatory six damage.
            let rally = Condition {
                ctype: ConditionType::ControllerCooperationAtLeast,
                value: 10,
                keyword: None,
                card_type: None,
                board_filter: None,
                card_filter: None,
                conditions: vec![],
                left: None,
                right: None,
                operator: None,
            };
            let mut base = Op::new(EffectKind::DamageUnit, TargetKind::EnemyUnit);
            base.amount = 6;
            base.requires_target = true;
            base.conditions.push(Condition {
                ctype: ConditionType::Not,
                value: 0,
                conditions: vec![rally.clone()],
                ..rally.clone()
            });
            let mut sweep = Op::new(EffectKind::DamageUnit, TargetKind::AllEnemyUnits);
            sweep.conditions.push(rally);
            sweep.amount_expr = Some(ValueExpression {
                etype: ExprType::ControllerBoardCount,
                value: 0,
                values: vec![],
                card_filter: None,
                board_filter: Some(BoardFilter {
                    card_type: Some("\u{968f}\u{4ece}".into()),
                    ..BoardFilter::default()
                }),
                binding_key: None,
            });
            if **first == base && **second == sweep {
                base.conditions.clear();
                return Ops::from(vec![OpRef::new(base), second.clone()]);
            }
        }
        return r.operations;
    }
    const RUSTY: i64 = 10022120;
    if (r.card_id, r.trigger) != (RUSTY, Trigger::SuperEvolve) {
        return r.operations;
    }
    // Frozen Basic 10022120 (both faces): draw all Rustys, then grant them Storm.
    // Match the shipped pair exactly so other bundles' rules are not rewritten.
    let mut draw = Op::new(EffectKind::DrawFiltered, TargetKind::OwnLeader);
    draw.amount = 3;
    draw.deck_filter = Some(DeckFilter {
        card_id: Some(RUSTY),
        ..DeckFilter::default()
    });
    draw.target_key = Some("drawn_rustys".into());
    let mut storm = Op::new(EffectKind::AddKeyword, TargetKind::PreviousTarget);
    storm.target_key = draw.target_key.clone();
    storm.keyword = Some(Rt::Storm.as_str().into());
    if let [first, second] = &*r.operations {
        if **first == draw && **second == storm {
            draw.kind = EffectKind::DrawFilteredAll;
            draw.amount = 0;
            return Ops::from(vec![OpRef::new(draw), second.clone()]);
        }
    }
    r.operations
}

fn normalize_listener(card_id: i64, mut d: CardListenerDefinition) -> CardListenerDefinition {
    if matches!(card_id, 10731310 | 10733310) && d.card_id == card_id {
        // Slave Call and Glutton Spell have no end-of-turn limit on their Rite discount.
        let mut discount = Op::new(EffectKind::ChangeCost, TargetKind::SelfTarget);
        discount.mode = Some(CostChangeMode::Add);
        discount.amount = -1;
        discount.duration = ModifierDuration::UntilEndOfTurn;
        if d.zone == ListenerZone::Hand
            && d.event == EventType::EarthRiteActivated
            && d.event_scope == EventScope::OwnerEvent
            && d.turn_scope == TurnScope::AnyTurn
            && d.source_relation == SourceRelation::Any
            && d.conditions.is_empty()
            && d.event_filter.is_none()
            && !d.once_per_turn
            && d.max_activations.is_none()
        {
            if let [op] = &*d.operations {
                if **op == discount {
                    discount.duration = ModifierDuration::Permanent;
                    d.operations = Ops::from(vec![OpRef::new(discount)]);
                }
            }
        }
        return d;
    }
    const ORMELIO: i64 = 10964120;
    if (card_id, d.card_id, d.zone, d.event, d.event_scope)
        != (ORMELIO, ORMELIO, ListenerZone::Board, EventType::AmuletDestroyed, EventScope::OwnerEvent)
        || d.operations.len() != 3
    {
        return d;
    }
    // Ormelio's printed cycle returns to phase 1 after phase 3. Recognize
    // only its shipped 1..=30 branch predicates; leave other rules alone.
    let mut operations = Vec::with_capacity(3);
    for (phase, op) in (1..=3).zip(d.operations.iter()) {
        let [any] = op.conditions.as_slice() else { return d };
        if op.kind != EffectKind::Conditional
            || any.ctype != ConditionType::Any
            || any.conditions.len() != 10
            || !any.conditions.iter().zip((phase..=30).step_by(3)).all(|(c, n)| {
                c.ctype == ConditionType::ListenerActivationCountEquals && c.value == n
            })
        {
            return d;
        }
        let mut predicate = any.clone();
        predicate.ctype = ConditionType::ListenerThreeStepPhaseEquals;
        predicate.value = phase;
        predicate.conditions.clear();
        let mut op = (**op).clone();
        op.conditions = vec![predicate];
        operations.push(OpRef::new(op));
    }
    d.operations = Ops::from(operations);
    d
}

fn build(raw: RawBundle) -> Result<Bundle, String> {
    if raw.format != "swb-core-bundle/1" {
        return Err(format!("unsupported bundle format {}", raw.format));
    }
    let mut cards = Vec::with_capacity(raw.cards.len());
    let mut card_index = HashMap::default();
    for (i, c) in raw.cards.into_iter().enumerate() {
        let mut abilities = 0u64;
        for a in &c.abilities {
            let k = AbilityKeyword::from_str_opt(a).ok_or_else(|| format!("unknown ability {a}"))?;
            abilities |= k.bit();
        }
        let mut orig: Vec<&'static str> = c
            .keywords
            .iter()
            .map(|k| -> &'static str {
                let n = kw::normalize_name(k);
                Box::leak(n.to_string().into_boxed_str())
            })
            .collect();
        orig.sort();
        orig.dedup();
        let mut orig_rt: RtMask = 0;
        for k in &orig {
            if let Some(rt) = Rt::from_str_opt(k) {
                orig_rt |= rt.bit();
            }
        }
        card_index.insert(c.card_id, i as u32);
        cards.push(CardDef {
            is_follower: &*c.card_type == "随从",
            is_amulet: &*c.card_type == "护符",
            is_spell: &*c.card_type == "法术",
            card_id: c.card_id,
            card_set_id: c.card_set_id,
            class_id: c.class_id,
            class_name: c.class_name,
            name: c.name,
            cost: c.cost,
            card_type: c.card_type,
            attack: c.attack,
            life: c.life,
            keywords: c.keywords,
            support_level: c.support_level,
            is_collectible: c.is_collectible,
            fanfare_effects: c.fanfare_effects,
            ability_keywords: c.ability_keywords,
            tribe_id: c.tribe_id,
            tribe_name: c.tribe_name,
            abilities,
            orig_kw: orig,
            orig_rt,
            index: i as u32,
            has_listeners: false,
            listener_event_words: [0; LISTENER_EVENT_WORDS],
            sb_reduction: 0,
            cannot_play: false,
        });
    }
    let mut rules = HashMap::default();
    for r in raw.rules {
        rules.insert((r.card_id, r.trigger), normalize_rule(r));
    }
    let mut emblem_defs = HashMap::default();
    let mut emblem_order = Vec::new();
    for (k, v) in raw.emblem_defs {
        let key: Str = Str::leak(&k);
        emblem_order.push(key.clone());
        emblem_defs.insert(key, &*Box::leak(Box::new(v)));
    }
    let mut b = Bundle {
        format: raw.format,
        upstream_commit: raw.upstream_commit,
        rules_sha256: raw.rules_sha256,
        cards,
        card_index,
        rules,
        countdowns: raw.countdowns.into_iter().collect(),
        passives: raw.passives.into_iter().collect(),
        play_modes: raw.play_modes.into_iter().collect(),
        emblem_defs,
        emblem_order,
        fusion_defs: raw.fusion_defs.into_iter().collect(),
        invocation_defs: raw.invocation_defs.into_iter().collect(),
        activation_defs: raw.activation_defs.into_iter().collect(),
        faith_defs: raw.faith_defs.into_iter().map(|(k, v)| (k, &*Box::leak(Box::new(v)))).collect(),
        union_burst_defs: raw.union_burst_defs.into_iter().collect(),
        listener_defs: raw
            .listener_defs
            .into_iter()
            .map(|(k, v)| (k, v.into_iter().map(|d| &*Box::leak(Box::new(normalize_listener(k, d)))).collect()))
            .collect(),
        listener_events: [false; EventType::ALL.len()],
        intrinsic_keyword_defs: raw
            .intrinsic_keyword_defs
            .into_iter()
            .map(|(k, v)| (k, v.into_iter().map(|s| Str::leak(&s)).collect()))
            .collect(),
        vanilla_card_ids: raw.vanilla_card_ids,
        empty: crate::types::empty_ops(),
    };
    for d in b.listener_defs.values().flatten() {
        b.listener_events[d.event as usize] = true;
    }
    for i in 0..b.cards.len() {
        let cid = b.cards[i].card_id;
        let mut listener_event_words = [0; LISTENER_EVENT_WORDS];
        for d in b.listeners_for(cid) {
            let event = d.event as usize;
            listener_event_words[event / 64] |= 1 << (event % 64);
        }
        let sb = b.spellboost_cost_reduction(cid);
        let cp = b.cannot_be_played(cid);
        let c = &mut b.cards[i];
        c.has_listeners = listener_event_words.iter().any(|&word| word != 0);
        c.listener_event_words = listener_event_words;
        c.sb_reduction = sb;
        c.cannot_play = cp;
    }
    Ok(b)
}

impl Bundle {
    pub fn card(&'static self, card_id: i64) -> Option<Card> {
        self.card_index.get(&card_id).map(|&i| &self.cards[i as usize])
    }
    pub fn operations_for(&self, card_id: i64, trigger: Trigger) -> &Ops {
        self.rules.get(&(card_id, trigger)).unwrap_or(&self.empty)
    }
    pub fn has_rule(&self, card_id: i64, trigger: Trigger) -> bool {
        self.rules.get(&(card_id, trigger)).map_or(false, |o| !o.is_empty())
    }
    pub fn countdown_for(&self, card_id: i64) -> Option<i64> {
        self.countdowns.get(&card_id).copied()
    }
    pub fn modes_for(&self, card_id: i64) -> &[PlayModeDefinition] {
        self.play_modes.get(&card_id).map_or(&[], |v| v.as_slice())
    }
    pub fn emblem_def(&self, id: &str) -> Option<&&'static EmblemDefinition> {
        self.emblem_defs.get(id)
    }
    pub fn fusion_for(&self, card_id: i64) -> Option<&FusionDefinition> {
        self.fusion_defs.get(&card_id)
    }
    pub fn invocation_for(&self, card_id: i64) -> Option<&InvocationDefinition> {
        self.invocation_defs.get(&card_id)
    }
    pub fn activation_for(&self, card_id: i64) -> Option<&ActivationDefinition> {
        self.activation_defs.get(&card_id)
    }
    pub fn faith_for(&self, card_id: i64) -> Option<&&'static FaithDefinition> {
        self.faith_defs.get(&card_id)
    }
    pub fn union_bursts_for(&self, card_id: i64) -> &[UnionBurstDefinition] {
        self.union_burst_defs.get(&card_id).map_or(&[], |v| v.as_slice())
    }
    pub(crate) fn has_listener_event(&self, event: EventType) -> bool {
        self.listener_events[event as usize]
    }
    pub fn listeners_for(&self, card_id: i64) -> &[&'static CardListenerDefinition] {
        self.listener_defs.get(&card_id).map_or(&[], |v| v.as_slice())
    }
    pub fn intrinsic_keywords_for(&self, card_id: i64) -> &[Str] {
        self.intrinsic_keyword_defs.get(&card_id).map_or(&[], |v| v.as_slice())
    }
    fn passives_for(&self, card_id: i64) -> &[CardPassive] {
        self.passives.get(&card_id).map_or(&[], |v| v.as_slice())
    }
    pub fn spellboost_cost_reduction(&self, card_id: i64) -> i64 {
        self.passives_for(card_id)
            .iter()
            .find(|p| &*p.kind == "spellboost_cost_reduction")
            .map_or(0, |p| p.amount)
    }
    pub fn attacks_per_turn(&self, card_id: i64) -> i64 {
        self.passives_for(card_id)
            .iter()
            .filter(|p| &*p.kind == "attacks_per_turn")
            .map(|p| p.amount)
            .max()
            .unwrap_or(1)
    }
    fn has_passive(&self, card_id: i64, kind: &str) -> bool {
        self.passives_for(card_id).iter().any(|p| &*p.kind == kind)
    }
    pub fn cannot_be_played(&self, card_id: i64) -> bool {
        self.has_passive(card_id, "cannot_be_played")
    }
    pub fn banish_on_leave(&self, card_id: i64) -> bool {
        self.has_passive(card_id, "banish_on_leave")
    }
    pub fn cannot_be_destroyed_by_effects(&self, card_id: i64) -> bool {
        self.has_passive(card_id, "cannot_be_destroyed_by_effects")
    }
    pub fn incoming_damage_replacement(&self, card_id: i64) -> Option<(i64, i64)> {
        self.passives_for(card_id)
            .iter()
            .find(|p| &*p.kind == "incoming_damage_replacement")
            .map(|p| (p.threshold.expect("incoming_damage_replacement passive lacks threshold"), p.amount))
    }
    pub fn forces_enemy_ability_target(&self, card_id: i64) -> bool {
        self.has_passive(card_id, "forces_enemy_ability_target")
    }
    pub fn ignores_ward(&self, card_id: i64) -> bool {
        self.has_passive(card_id, "ignores_ward")
    }
    /// `non_intrinsic_keywords` as runtime mask (values are runtime keywords).
    pub fn non_intrinsic_keywords(&self, card_id: i64) -> Vec<Str> {
        let mut v: Vec<Str> = self
            .passives_for(card_id)
            .iter()
            .filter(|p| &*p.kind == "non_intrinsic_keyword")
            .filter_map(|p| p.keyword.clone())
            .collect();
        v.sort();
        v.dedup();
        v
    }
}
