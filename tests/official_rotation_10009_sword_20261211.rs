use serde_json::json;
use swb_core::bundle::{bundle, load_bundle};
use swb_core::engine::{Engine, GameConfig};
use swb_core::kw::Rt;
use swb_core::state::{CardOrigin, Command, DeckEntry, PlayerState};

// Publisher expectations: RULE-BEHAVIOR-SET10009-SWORD-RUNE.md and the pre-run packet.
const SCOUT: i64 = 10921110;
const CAVALRY: i64 = 10921120;
const PHALANX: i64 = 10921310;
const GUNNER: i64 = 10922110;
const COMMANDER: i64 = 10922120;
const BOND: i64 = 10922310;
const MATE: i64 = 10923110;
const AGE: i64 = 10923310;
const BARBAROS: i64 = 10924110;
const BELTEZOR: i64 = 10924120;
const KNIGHT: i64 = 90021120;
const FLAG: i64 = 90021210;
const DAGGER: i64 = 90021310;
const CUP: i64 = 90021320;
const BOOTS: i64 = 90021330;
const NECKLACE: i64 = 90021340;
const FIGHTER: i64 = 10001110;
const BELL: i64 = 10001120;
const LENS: i64 = 10001210;
const HENRIETTE: i64 = 10002110;
const MAMMOTH: i64 = 10002120;
const KIDS: i64 = 10701110;
const VIGOR: i64 = 10802310;
const DRAWS: [i64; 8] = [BELL, LENS, KIDS, BELL, LENS, KIDS, BELL, LENS];

fn position(pp: i64, own: &[i64], allies: &[i64], enemy: &[i64], foes: &[i64]) -> Engine {
    load_bundle(concat!(env!("CARGO_MANIFEST_DIR"), "/data/bundle.json")).unwrap();
    let card = |id| bundle().card(id).unwrap();
    let deck = || {
        DRAWS
            .iter()
            .rev()
            .map(|&id| DeckEntry::plain(card(id)))
            .collect()
    };
    let mut g = Engine::new(vec![], vec![], 2, 2, 17, GameConfig::official());
    g.state.turn = 19;
    g.state.mulligan_completed = [true; 2];
    for (seat, (hand, board)) in [(own, allies), (enemy, foes)].into_iter().enumerate() {
        let seat = seat as i64;
        let mut p = PlayerState::new(deck(), 2, swb_core::engine::CLASS_NAMES[2].into());
        p.turns_started = 10 - seat;
        p.max_mana = 10 - seat;
        p.mana = if seat == 0 { pp } else { 0 };
        p.health = if seat == 0 { 15 } else { 20 };
        p.evolution_points = 1;
        p.super_evolution_points = 1;
        *g.pm(seat) = p;
        for &id in hand {
            assert!(!card(id).is_token(), "fixture injected a token into hand");
            g.append_hand_card(seat, DeckEntry::plain(card(id)), CardOrigin::Deck, None);
        }
        for &id in board {
            assert!(!card(id).is_token(), "fixture injected a token onto board");
            let entity = g
                .summon_follower_to_board(
                    seat,
                    card(id),
                    "fixture",
                    None,
                    CardOrigin::Deck,
                    None,
                    &[],
                )
                .unwrap();
            let u = g.find_unit_mut(entity);
            u.summoned_this_turn = false;
            u.can_attack = true;
            u.rush_only = false;
            assert_eq!(
                (u.attack, u.health),
                (card(id).attack.unwrap(), card(id).life.unwrap())
            );
        }
    }
    assert_eq!(g.current_player(), 0);
    g.record_events = true;
    eprintln!(
        "RX10009S_INPUT {}",
        json!({"pp": pp,
        "viewer": {"seat_class": 2, "hand": own, "board": allies, "deck": DRAWS},
        "opponent": {"seat_class": 2, "hand": enemy, "board": foes, "deck": DRAWS}})
    );
    g
}

#[track_caller]
fn step(g: &mut Engine, cmd: Command) {
    assert!(
        g.legal_commands().contains(&cmd),
        "fixture command not offered: {cmd:?}"
    );
    g.apply(&cmd);
    assert!(!g.terminated(), "fixture terminated: {cmd:?}");
}

#[track_caller]
fn settled(g: &Engine) {
    assert!(g.state.pending_choice.is_none(), "unsettled action");
}

fn end(g: &mut Engine) {
    let seat = g.current_player();
    step(g, Command::EndTurn { player_index: seat });
    settled(g);
    assert_eq!(g.current_player(), 1 - seat);
}

fn play_cmd(g: &Engine, id: i64, mode: &'static str) -> Command {
    let seat = g.current_player();
    let i = g
        .p(seat)
        .hand
        .iter()
        .position(|h| h.card_id() == id)
        .unwrap();
    Command::PlayCard {
        player_index: seat,
        hand_index: i as i64,
        mode_id: mode.into(),
    }
}

#[track_caller]
fn play(g: &mut Engine, id: i64, mode: &'static str, cost: i64) {
    let seat = g.current_player();
    let before = g.p(seat).mana;
    let cmd = play_cmd(g, id, mode);
    step(g, cmd);
    assert_eq!(g.p(seat).mana, before - cost, "paid card {id}, {mode}");
}

#[track_caller]
fn normal(g: &mut Engine, id: i64, cost: i64) {
    play(g, id, "normal", cost);
}

#[track_caller]
fn choose(
    g: &mut Engine,
    options: &[(Option<i64>, Option<i64>)],
    picked: (Option<i64>, Option<i64>),
) {
    let seat = g.current_player();
    let r = g.state.pending_choice.as_ref().expect("target choice");
    assert_eq!(r.player_index, seat);
    let mut actual: Vec<_> = r
        .options
        .iter()
        .map(|o| (o.entity_id, o.leader_player_index))
        .collect();
    actual.sort_unstable();
    let mut expected = options.to_vec();
    expected.sort_unstable();
    assert_eq!(actual, expected, "target filter");
    let option_id = r
        .options
        .iter()
        .find(|o| (o.entity_id, o.leader_player_index) == picked)
        .unwrap()
        .option_id
        .clone();
    step(
        g,
        Command::Choose {
            player_index: seat,
            option_id,
        },
    );
    settled(g);
}

fn target(g: &mut Engine, ids: &[i64], picked: i64) {
    let options: Vec<_> = ids.iter().map(|&id| (Some(id), None)).collect();
    choose(g, &options, (Some(picked), None));
}

fn evolve(g: &mut Engine, id: i64, sep: bool) {
    let p = g.p(0);
    let points = (p.evolution_points, p.super_evolution_points);
    step(
        g,
        if sep {
            Command::SuperEvolve {
                player_index: 0,
                unit_id: id,
            }
        } else {
            Command::Evolve {
                player_index: 0,
                unit_id: id,
            }
        },
    );
    let p = g.p(0);
    assert_eq!(
        (p.evolution_points, p.super_evolution_points),
        (points.0 - i64::from(!sep), points.1 - i64::from(sep))
    );
}

fn ids(g: &Engine, seat: i64, id: i64) -> Vec<i64> {
    g.p(seat)
        .board
        .iter()
        .filter(|b| b.definition().card_id == id)
        .map(|b| b.entity_id())
        .collect()
}

#[track_caller]
fn one(g: &Engine, seat: i64, id: i64) -> i64 {
    let found = ids(g, seat, id);
    assert_eq!(found.len(), 1, "seat {seat}, print {id}");
    found[0]
}

fn hand(g: &Engine, seat: i64) -> Vec<(i64, i64)> {
    g.p(seat)
        .hand
        .iter()
        .map(|h| (h.card_id(), h.current_cost()))
        .collect()
}

fn stats(g: &Engine, id: i64) -> (i64, i64) {
    let u = g.find_unit(id);
    (u.attack, u.health)
}

fn has(g: &Engine, id: i64, kw: Rt) -> bool {
    g.find_unit(id).has_keyword(kw.as_str())
}

fn attack(g: &Engine, id: i64, target_id: Option<i64>) -> Command {
    Command::Attack {
        player_index: g.current_player(),
        attacker_id: id,
        target_id,
    }
}

fn can_hit(g: &mut Engine, id: i64, target_id: Option<i64>) -> bool {
    let cmd = attack(g, id, target_id);
    g.legal_commands().contains(&cmd)
}

fn hit(g: &mut Engine, id: i64, target: Option<i64>) {
    let cmd = attack(g, id, target);
    step(g, cmd);
    settled(g);
}

fn face(g: &mut Engine, id: i64, damage: i64) {
    let opponent = 1 - g.current_player();
    let before = g.p(opponent).health;
    hit(g, id, None);
    assert_eq!(g.p(opponent).health, before - damage);
}

fn count(g: &Engine, flag: i64) -> i64 {
    g.find_board_entity(Some(flag))
        .as_amulet()
        .unwrap()
        .countdown
        .unwrap()
}

fn trace(g: &Engine, from: usize) -> Vec<(&'static str, Option<i64>, Option<i64>)> {
    g.recorded_events[from..]
        .iter()
        .filter(|e| {
            matches!(
                e.kind,
                "amulet_entered" | "damage_applied" | "card_added_to_hand"
            )
        })
        .map(|e| (e.kind, e.card_id.or(e.target_card_id), e.amount))
        .collect()
}

#[test]
fn cavalry_fresh_rush_and_enemy_ward() {
    let mut g = position(4, &[CAVALRY], &[FIGHTER], &[], &[FIGHTER, HENRIETTE]);
    let ally = one(&g, 0, FIGHTER);
    let foe = one(&g, 1, FIGHTER);
    normal(&mut g, CAVALRY, 4);
    settled(&g);
    let id = one(&g, 0, CAVALRY);
    assert_eq!(stats(&g, id), (5, 5));
    assert!(has(&g, id, Rt::Rush) && has(&g, id, Rt::Ward));
    assert!(!can_hit(&mut g, id, None));
    hit(&mut g, id, Some(foe));
    assert!(g.try_find_board_entity(foe).is_none());
    assert_eq!(stats(&g, id), (5, 3));
    end(&mut g);
    let foe = one(&g, 1, HENRIETTE);
    assert!(!can_hit(&mut g, foe, None) && !can_hit(&mut g, foe, Some(ally)));
    hit(&mut g, foe, Some(id));
    assert!(g.try_find_board_entity(id).is_none());
    assert_eq!(stats(&g, ally), (2, 2));
}

#[test]
fn phalanx_base_and_enhanced_knights_have_ward() {
    for (pp, mode, payment, n) in [(5, "normal", 2, 1), (6, "enhance_6", 6, 5)] {
        let mut g = position(pp, &[PHALANX], &[], &[], &[FIGHTER]);
        let foe = one(&g, 1, FIGHTER);
        let other_mode = if n == 1 { "enhance_6" } else { "normal" };
        assert!(!g
            .legal_commands()
            .contains(&play_cmd(&g, PHALANX, other_mode)));
        play(&mut g, PHALANX, mode, payment);
        settled(&g);
        let knights = ids(&g, 0, KNIGHT);
        assert_eq!((knights.len(), g.p(0).board.len()), (n, n));
        assert!(ids(&g, 1, KNIGHT).is_empty() && hand(&g, 0).is_empty());
        for &id in &knights {
            assert_eq!(stats(&g, id), (2, 2));
            assert!(has(&g, id, Rt::Ward));
            assert!(!can_hit(&mut g, id, None) && !can_hit(&mut g, id, Some(foe)));
        }
        end(&mut g);
        assert!(!can_hit(&mut g, foe, None));
        for &id in &knights {
            assert!(can_hit(&mut g, foe, Some(id)));
        }
        hit(&mut g, foe, Some(knights[0]));
        assert!(g.try_find_board_entity(knights[0]).is_none());
        assert_eq!(ids(&g, 0, KNIGHT).len(), n - 1);
    }
}

#[test]
fn commander_only_enhance_buffs_self_and_two_generated_knights() {
    for boosted in [false, true] {
        let held = if boosted {
            vec![PHALANX, BOND, COMMANDER]
        } else {
            vec![PHALANX, BOND, COMMANDER, KIDS]
        };
        let mut g = position(2, &held, &[], &[], &[MAMMOTH]);
        normal(&mut g, PHALANX, 2);
        let old = one(&g, 0, KNIGHT);
        end(&mut g);
        end(&mut g);
        let foe = one(&g, 1, MAMMOTH);
        normal(&mut g, BOND, 3);
        target(&mut g, &[foe], foe);
        if !boosted {
            normal(&mut g, KIDS, 2);
        }
        let (mode, cost) = if boosted {
            ("enhance_7", 7)
        } else {
            ("normal", 5)
        };
        assert_eq!(g.p(0).mana, cost);
        play(&mut g, COMMANDER, mode, cost);
        settled(&g);
        let commander = one(&g, 0, COMMANDER);
        let knights = ids(&g, 0, KNIGHT);
        assert_eq!(knights.len(), 3);
        assert_eq!(knights[0], old);
        assert_eq!(stats(&g, old), (2, 2));
        assert!(has(&g, old, Rt::Ward) && !has(&g, old, Rt::Rush));
        for (id, atk, hp) in [(commander, 4, 4), (knights[1], 2, 2), (knights[2], 2, 2)] {
            assert_eq!(stats(&g, id), (atk + if boosted { 3 } else { 0 }, hp));
            assert_eq!(has(&g, id, Rt::Rush), boosted);
            assert_eq!(can_hit(&mut g, id, Some(foe)), boosted);
            assert!(!can_hit(&mut g, id, None) && !has(&g, id, Rt::Ward));
        }
    }
}

#[test]
fn bond_targets_enemy_and_replays_exact_one_pp_copy() {
    let mut g = position(4, &[BOND], &[FIGHTER], &[], &[MAMMOTH, HENRIETTE]);
    let mammoth = one(&g, 1, MAMMOTH);
    let other = one(&g, 1, HENRIETTE);
    let ally = one(&g, 0, FIGHTER);
    let original = g.p(0).hand[0].entity_id;
    normal(&mut g, BOND, 3);
    target(&mut g, &[mammoth, other], mammoth);
    assert_eq!(stats(&g, mammoth), (10, 5));
    assert_eq!(hand(&g, 0), [(BOND, 1)]);
    assert_ne!(g.p(0).hand[0].entity_id, original);
    normal(&mut g, BOND, 1);
    target(&mut g, &[mammoth, other], mammoth);
    assert!(g.try_find_board_entity(mammoth).is_none());
    assert_eq!((stats(&g, other), stats(&g, ally)), ((3, 3), (2, 2)));
    assert_eq!((g.p(0).health, g.p(1).health), (15, 20));
    assert!(hand(&g, 0).is_empty());
}

#[test]
fn bond_cost_two_from_vigor_does_not_copy() {
    let mut g = position(5, &[VIGOR], &[], &[BOND], &[MAMMOTH]);
    let foe = one(&g, 1, MAMMOTH);
    normal(&mut g, VIGOR, 3);
    settled(&g);
    assert_eq!(hand(&g, 0), [(BOND, 2), (BELL, 2)]);
    assert_eq!(hand(&g, 1), [(BOND, 3)]);
    normal(&mut g, BOND, 2);
    target(&mut g, &[foe], foe);
    assert_eq!(stats(&g, foe), (10, 5));
    assert_eq!(hand(&g, 0), [(BELL, 2)]);
}

#[test]
fn bond_cannot_play_without_an_enemy_follower() {
    let mut g = position(3, &[BOND], &[FIGHTER], &[], &[]);
    assert!(!g.legal_commands().contains(&play_cmd(&g, BOND, "normal")));
}

#[test]
fn age_places_flags_before_enemy_only_area_damage() {
    for (pp, mode, cost, flags, damage) in [(5, "normal", 4, 1, 2), (6, "enhance_6", 6, 2, 4)] {
        let mut g = position(pp, &[AGE], &[MAMMOTH], &[], &[MAMMOTH, CAVALRY]);
        let start = g.recorded_events.len();
        let other = if pp == 5 { "enhance_6" } else { "normal" };
        assert!(!g.legal_commands().contains(&play_cmd(&g, AGE, other)));
        play(&mut g, AGE, mode, cost);
        settled(&g);
        assert_eq!(ids(&g, 0, FLAG).len(), flags);
        assert!(ids(&g, 1, FLAG).is_empty());
        assert_eq!(stats(&g, one(&g, 0, MAMMOTH)), (10, 10));
        assert_eq!(stats(&g, one(&g, 1, MAMMOTH)), (10, 10 - damage));
        assert_eq!(stats(&g, one(&g, 1, CAVALRY)), (5, 5 - damage));
        assert_eq!((g.p(0).health, g.p(1).health), (15, 20));
        let events = trace(&g, start);
        assert_eq!(events.len(), flags + 2);
        assert_eq!(
            events[..flags],
            vec![("amulet_entered", Some(FLAG), None); flags]
        );
        assert!(events[flags..]
            .iter()
            .all(|e| e.0 == "damage_applied" && e.2 == Some(damage)));
    }
}

#[test]
fn beltezor_three_face_attacks_and_reset() {
    let mut g = position(10, &[BELTEZOR], &[], &[], &[]);
    normal(&mut g, BELTEZOR, 10);
    let id = one(&g, 0, BELTEZOR);
    assert_eq!(stats(&g, id), (2, 12));
    assert!(has(&g, id, Rt::Storm));
    for expected in [14, 8] {
        for _ in 0..3 {
            face(&mut g, id, 2);
        }
        assert_eq!(g.p(1).health, expected);
        assert!(!can_hit(&mut g, id, None));
        if expected == 14 {
            end(&mut g);
            end(&mut g);
        }
    }
}

#[test]
fn beltezor_bane_ward_and_aura() {
    let mut g = position(10, &[BELTEZOR], &[FIGHTER], &[BOND], &[MAMMOTH]);
    let ally = one(&g, 0, FIGHTER);
    let foe = one(&g, 1, MAMMOTH);
    normal(&mut g, BELTEZOR, 10);
    let id = one(&g, 0, BELTEZOR);
    for kw in [Rt::Bane, Rt::Ward, Rt::Aura] {
        assert!(has(&g, id, kw));
    }
    end(&mut g);
    assert!(can_hit(&mut g, foe, Some(id)));
    assert!(!can_hit(&mut g, foe, Some(ally)) && !can_hit(&mut g, foe, None));
    normal(&mut g, BOND, 3);
    target(&mut g, &[ally], ally);
    assert!(g.try_find_board_entity(ally).is_none());
    assert_eq!(stats(&g, id), (2, 12));
    end(&mut g);
    hit(&mut g, id, Some(foe));
    assert!(
        g.try_find_board_entity(foe).is_none(),
        "Bane must kill the 10-HP target"
    );
    assert_eq!(stats(&g, id), (2, 2));
}

#[test]
fn scout_paid_ep_sep_and_generated_boots() {
    for sep in [false, true] {
        let mut g = position(5, &[SCOUT, SCOUT], &[], &[], &[MAMMOTH]);
        normal(&mut g, SCOUT, 2);
        let scout = one(&g, 0, SCOUT);
        let first = one(&g, 0, FLAG);
        assert_eq!(stats(&g, scout), (2, 2));
        assert_eq!(count(&g, first), 7);
        assert_eq!(hand(&g, 0), [(SCOUT, 2)]);
        evolve(&mut g, scout, sep);
        settled(&g);
        assert_eq!(ids(&g, 0, FLAG), [first]);
        assert_eq!(hand(&g, 0), [(SCOUT, 2), (BOOTS, 1)]);
        let pre = stats(&g, scout);
        normal(&mut g, SCOUT, 2);
        let fresh = ids(&g, 0, SCOUT)[1];
        let foe = one(&g, 1, MAMMOTH);
        assert!(!can_hit(&mut g, fresh, Some(foe)));
        normal(&mut g, BOOTS, 1);
        target(&mut g, &[scout, fresh], fresh);
        assert_eq!(stats(&g, scout), pre);
        assert_eq!(stats(&g, fresh), (3, 2));
        assert!(has(&g, fresh, Rt::Rush));
        assert!(can_hit(&mut g, fresh, Some(foe)) && !can_hit(&mut g, fresh, None));
        assert_eq!(
            ids(&g, 0, FLAG)
                .iter()
                .map(|&id| count(&g, id))
                .collect::<Vec<_>>(),
            [6, 6]
        );
    }
}

#[test]
fn gunner_flag_then_cup_with_rush_and_two_heal() {
    let mut g = position(4, &[GUNNER], &[], &[], &[MAMMOTH]);
    let start = g.recorded_events.len();
    normal(&mut g, GUNNER, 3);
    settled(&g);
    let id = one(&g, 0, GUNNER);
    let flag = one(&g, 0, FLAG);
    let foe = one(&g, 1, MAMMOTH);
    assert_eq!(stats(&g, id), (4, 2));
    assert_eq!(count(&g, flag), 7);
    assert_eq!(
        trace(&g, start),
        [
            ("amulet_entered", Some(FLAG), None),
            ("card_added_to_hand", Some(CUP), None)
        ]
    );
    assert_eq!(hand(&g, 0), [(CUP, 1)]);
    assert!(has(&g, id, Rt::Rush) && can_hit(&mut g, id, Some(foe)) && !can_hit(&mut g, id, None));
    assert_eq!((g.p(0).health, g.p(1).health), (15, 20));
    normal(&mut g, CUP, 1);
    assert_eq!((g.p(0).health, g.p(1).health, count(&g, flag)), (17, 20, 6));
}

#[test]
fn generated_flag_owner_boundaries_and_expiry() {
    for spell in [false, true] {
        let mut g = position(5, &[GUNNER, SCOUT], &[], &[GUNNER], &[]);
        normal(&mut g, GUNNER, 3);
        let old = one(&g, 0, FLAG);
        normal(&mut g, SCOUT, 2);
        assert_eq!(count(&g, old), 7, "own follower play is not a spell");
        let own = ids(&g, 0, FLAG);
        assert_eq!(own.len(), 2);
        end(&mut g);
        assert_eq!(count(&g, old), 7, "enemy start is not owner start");
        normal(&mut g, GUNNER, 3);
        normal(&mut g, CUP, 1);
        let other = one(&g, 1, FLAG);
        assert_eq!(count(&g, other), 6);
        assert_eq!(
            count(&g, old),
            7,
            "enemy spell does not tick an allied Flag"
        );
        end(&mut g);
        for remaining in (1..=6).rev() {
            assert!(own.iter().all(|&id| count(&g, id) == remaining));
            assert_eq!(count(&g, other), remaining);
            if remaining != 1 {
                end(&mut g);
                end(&mut g);
            }
        }
        if spell {
            normal(&mut g, CUP, 1);
            assert_eq!(count(&g, other), 1);
            assert_eq!((g.p(0).health, g.p(1).health), (17, 16));
        } else {
            end(&mut g);
            assert_eq!((g.p(0).health, g.p(1).health), (13, 20));
            assert!(own.iter().all(|&id| count(&g, id) == 1));
            end(&mut g);
            assert_eq!((g.p(0).health, g.p(1).health), (13, 16));
        }
        assert!(ids(&g, 0, FLAG).is_empty());
        assert!(own
            .iter()
            .all(|&id| g.p(0).graveyard.iter().any(|e| e.entity_id == id)));
    }
}

#[test]
fn mate_paid_ep_sep_repeat_and_sep_products() {
    for (sep, dagger_face) in [(false, false), (true, false), (true, true)] {
        let mut g = position(5, &[MATE], &[FIGHTER], &[], &[MAMMOTH, CAVALRY]);
        let foe = one(&g, 1, MAMMOTH);
        let other = one(&g, 1, CAVALRY);
        let ally = one(&g, 0, FIGHTER);
        normal(&mut g, MATE, 5);
        let start = g.recorded_events.len();
        target(&mut g, &[foe, other], foe);
        assert_eq!(
            trace(&g, start),
            [
                ("damage_applied", Some(MAMMOTH), Some(3)),
                ("amulet_entered", Some(FLAG), None)
            ]
        );
        let mate = one(&g, 0, MATE);
        assert_eq!(stats(&g, mate), (3, 3));
        assert_eq!((stats(&g, foe).1, stats(&g, other).1), (7, 5));
        assert_eq!(ids(&g, 0, FLAG).len(), 1);
        assert!(hand(&g, 0).is_empty());
        evolve(&mut g, mate, sep);
        target(&mut g, &[foe, other], other);
        assert_eq!((stats(&g, foe).1, stats(&g, other).1), (7, 2));
        assert_eq!(ids(&g, 0, FLAG).len(), 2);
        if !sep {
            assert!(hand(&g, 0).is_empty());
            continue;
        }
        let mut products = hand(&g, 0);
        products.sort_unstable();
        assert_eq!(products, [(DAGGER, 0), (NECKLACE, 0)]);
        normal(&mut g, DAGGER, 0);
        choose(
            &mut g,
            &[(Some(foe), None), (Some(other), None), (None, Some(1))],
            if dagger_face {
                (None, Some(1))
            } else {
                (Some(foe), None)
            },
        );
        assert_eq!(
            (stats(&g, foe).1, g.p(1).health),
            if dagger_face { (7, 19) } else { (6, 20) }
        );
        let before = stats(&g, mate);
        normal(&mut g, NECKLACE, 0);
        target(&mut g, &[ally, mate], ally);
        assert_eq!(stats(&g, ally), (2, 3));
        assert!(has(&g, ally, Rt::Ward));
        assert_eq!(stats(&g, mate), before);
        end(&mut g);
        assert!(
            can_hit(&mut g, foe, Some(ally))
                && !can_hit(&mut g, foe, Some(mate))
                && !can_hit(&mut g, foe, None)
        );
    }
}

#[test]
fn barbaros_reduces_existing_and_new_own_flags_only() {
    let mut g = position(2, &[SCOUT, BOND, BARBAROS], &[], &[SCOUT], &[MAMMOTH]);
    normal(&mut g, SCOUT, 2);
    let old = one(&g, 0, FLAG);
    end(&mut g);
    normal(&mut g, SCOUT, 2);
    let theirs = one(&g, 1, FLAG);
    end(&mut g);
    let mammoth = one(&g, 1, MAMMOTH);
    let scout = one(&g, 1, SCOUT);
    normal(&mut g, BOND, 3);
    target(&mut g, &[mammoth, scout], mammoth);
    assert_eq!((count(&g, old), count(&g, theirs)), (5, 7));
    normal(&mut g, BARBAROS, 7);
    settled(&g);
    let fresh = one(&g, 0, FLAG);
    assert_ne!(fresh, old);
    assert_eq!((count(&g, fresh), count(&g, theirs)), (2, 7));
    assert!(g.p(0).graveyard.iter().any(|e| e.entity_id == old));
    assert_eq!((g.p(0).health, g.p(1).health), (15, 18));
    let barbaros = one(&g, 0, BARBAROS);
    assert_eq!(stats(&g, barbaros), (4, 3));
    assert!(has(&g, barbaros, Rt::Storm));
    face(&mut g, barbaros, 4);
}
