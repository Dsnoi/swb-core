use serde_json::json;
use swb_core::bundle::{bundle, load_bundle};
use swb_core::engine::Engine;
use swb_core::kw::Rt;
use swb_core::search::live::{build, LiveAmulet, LiveBoard, LiveSide, LiveSpec, LiveUnit};
use swb_core::state::{ChoiceKind, Command};

const THIEF: i64 = 10941110;
const CAVE: i64 = 10941120;
const TANTRUM: i64 = 10941310;
const BATTLER: i64 = 10942120;
const JAW: i64 = 10942310;
const ROGUE: i64 = 10943110;
const UNGIA: i64 = 10943310;
const AMBUSHER: i64 = 10942110;
const DRAKE: i64 = 90041110;
const FIGHTER: i64 = 10001110;
const BELL: i64 = 10001120;
const LENS: i64 = 10001210;
const HENRIETTE: i64 = 10002110;
const MAMMOTH: i64 = 10002120;
const BLACK_FLAME: i64 = 10743310;
const SCOUT: i64 = 11042120;
const KIDS: i64 = 10701110;

fn position(hand: &[i64], allies: &[i64], enemy_hand: &[i64], enemies: &[i64]) -> Engine {
    at_pp(hand, allies, enemy_hand, enemies, (10, 10))
}

fn at_pp(
    hand: &[i64],
    allies: &[i64],
    enemy_hand: &[i64],
    enemies: &[i64],
    pp: (i64, i64),
) -> Engine {
    load_bundle(concat!(env!("CARGO_MANIFEST_DIR"), "/data/bundle.json")).unwrap();
    let board = |ids: &[i64]| {
        ids.iter()
            .map(|&card| {
                if card == LENS {
                    return LiveBoard::Amulet(LiveAmulet {
                        card,
                        ..LiveAmulet::default()
                    });
                }
                let c = bundle().card(card).unwrap();
                LiveBoard::Unit(LiveUnit {
                    card,
                    atk: c.attack.unwrap(),
                    hp: c.life.unwrap(),
                    ..LiveUnit::default()
                })
            })
            .collect()
    };
    let mut game = build(&LiveSpec {
        seed: 17,
        first: 0,
        turn: Some(19),
        me: LiveSide {
            class_id: 4,
            hp: 12,
            pp: pp.0,
            max_pp: pp.1,
            evo: 1,
            super_evo: 1,
            turns_started: 10,
            extra_pp_available: Some(false),
            hand: hand.to_vec(),
            board: board(allies),
            deck: vec![BELL, HENRIETTE, LENS],
            ..LiveSide::default()
        },
        opp: LiveSide {
            class_id: 4,
            hp: 20,
            max_pp: 9,
            turns_started: 9,
            extra_pp_available: Some(false),
            hand: enemy_hand.to_vec(),
            board: board(enemies),
            deck_count: 2,
            ..LiveSide::default()
        },
    })
    .unwrap()
    .core;
    assert!(game.p(1).deck.iter().all(|e| e.card.card_id == MAMMOTH));
    assert_eq!(game.p(1).deck.len(), 2);
    game.record_events = true;
    eprintln!(
        "RX10009D_INPUT {}",
        json!({"pp": pp, "viewer": {"seat_class": 4, "hand": hand, "board": allies, "deck": [BELL, HENRIETTE, LENS]},
               "opponent": {"seat_class": 4, "hand": enemy_hand, "board": enemies, "deck": [MAMMOTH, MAMMOTH]}})
    );
    game
}

#[track_caller]
fn step(game: &mut Engine, cmd: Command) {
    assert!(game.legal_commands().contains(&cmd), "not offered: {cmd:?}");
    game.apply(&cmd);
    assert!(!game.terminated());
}

#[track_caller]
fn settled(game: &mut Engine, cmd: Command) {
    step(game, cmd);
    assert!(game.state.pending_choice.is_none());
}

fn end(game: &mut Engine) {
    let player_index = game.current_player();
    settled(game, Command::EndTurn { player_index });
    assert_eq!(game.current_player(), 1 - player_index);
}

fn play_index(game: &mut Engine, index: usize, mode: &'static str, net_cost: i64) {
    let player_index = game.current_player();
    let before = game.p(player_index).mana;
    settled(
        game,
        Command::PlayCard {
            player_index,
            hand_index: index as i64,
            mode_id: mode.into(),
        },
    );
    assert_eq!(game.p(player_index).mana, before - net_cost);
}

fn play(game: &mut Engine, card: i64, mode: &'static str, net_cost: i64) {
    let index = game
        .p(game.current_player())
        .hand
        .iter()
        .position(|h| h.card_id() == card)
        .unwrap();
    play_index(game, index, mode, net_cost);
}

fn play_available(game: &mut Engine, mode: &'static str) -> bool {
    game.legal_commands().contains(&Command::PlayCard {
        player_index: 0,
        hand_index: 0,
        mode_id: mode.into(),
    })
}

fn entity(game: &Engine, seat: i64, card: i64) -> i64 {
    let mut matches = game
        .p(seat)
        .board
        .iter()
        .filter(|b| b.definition().card_id == card);
    let id = matches.next().unwrap().entity_id();
    assert!(matches.next().is_none());
    id
}

fn attack(player_index: i64, attacker_id: i64, target_id: Option<i64>) -> Command {
    Command::Attack {
        player_index,
        attacker_id,
        target_id,
    }
}

fn stats(game: &Engine, id: i64) -> (i64, i64, i64) {
    let u = game.find_unit(id);
    (u.attack, u.health, u.max_health)
}

fn hand(game: &Engine) -> Vec<(i64, i64)> {
    game.p(0)
        .hand
        .iter()
        .map(|h| (h.card_id(), h.entity_id))
        .collect()
}

fn points(game: &Engine) -> (i64, i64, bool, bool) {
    let p = game.p(0);
    (
        p.evolution_points,
        p.super_evolution_points,
        p.evolved_this_turn,
        p.super_evolved_this_turn,
    )
}

fn lens(game: &mut Engine, offered: &[i64], selected: i64) {
    play(game, LENS, "normal", 2);
    let amulet_id = entity(game, 1, LENS);
    step(
        game,
        Command::ActivateAmulet {
            player_index: 1,
            amulet_id,
        },
    );
    choose_entities(game, ChoiceKind::Board, 1, offered, selected);
    assert!(game.state.pending_choice.is_none());
}

fn choose_entities(
    game: &mut Engine,
    kind: ChoiceKind,
    count: i64,
    offered: &[i64],
    selected: i64,
) {
    let legal = game.legal_commands();
    let request = game.state.pending_choice.as_ref().unwrap();
    let seat = game.current_player();
    assert_eq!(
        (
            request.player_index,
            request.choice_kind,
            request.target_count
        ),
        (seat, kind, count)
    );
    let mut actual = Vec::new();
    let mut choice = None;
    for cmd in legal {
        let Command::Choose {
            player_index,
            option_id,
        } = &cmd
        else {
            panic!("unexpected choice option: {cmd:?}");
        };
        assert_eq!(*player_index, seat);
        let target = request
            .options
            .iter()
            .find(|o| o.option_id == *option_id)
            .unwrap()
            .entity_id
            .unwrap();
        actual.push(target);
        if target == selected {
            choice = Some(cmd);
        }
    }
    actual.sort_unstable();
    let mut expected = offered.to_vec();
    expected.sort_unstable();
    assert_eq!(actual, expected);
    step(game, choice.unwrap());
}

fn hits(game: &Engine) -> Vec<(Option<i64>, i64)> {
    game.recorded_events
        .iter()
        .filter(|e| e.kind == "damage_applied")
        .map(|e| {
            assert_eq!((e.seat, e.target_seat), (0, Some(1)));
            (e.target_card_id, e.amount.unwrap())
        })
        .collect()
}

fn leader_hp(game: &Engine) -> (i64, i64) {
    (game.p(0).health, game.p(1).health)
}

#[test]
fn cave_overflow_uses_max_pp_and_preserves_paid_evolution() {
    for (max, evolved) in [(6, false), (7, true)] {
        let mut g = at_pp(&[CAVE], &[BELL], &[], &[MAMMOTH], (5, max));
        let foe = entity(&g, 1, MAMMOTH);
        assert_eq!(g.p(0).max_mana, max);
        play(&mut g, CAVE, "normal", 5);
        let cave = entity(&g, 0, CAVE);
        assert_eq!(g.find_unit(cave).evolved, evolved);
        assert!(!g.find_unit(cave).super_evolved);
        assert_eq!(stats(&g, cave), if evolved { (7, 5, 5) } else { (5, 3, 3) });
        assert_eq!(points(&g), (1, 1, false, false));
        assert_eq!(
            g.legal_commands().contains(&attack(0, cave, Some(foe))),
            evolved
        );
        assert!(!g.legal_commands().contains(&attack(0, cave, None)));
        assert!(hand(&g).is_empty());
        if evolved {
            let bell = entity(&g, 0, BELL);
            settled(
                &mut g,
                Command::Evolve {
                    player_index: 0,
                    unit_id: bell,
                },
            );
            assert_eq!(points(&g), (0, 1, true, false));
            assert_eq!(stats(&g, bell), (2, 4, 4));
            assert_eq!(g.p(0).mana, 0);
            assert_eq!(hand(&g).iter().map(|x| x.0).collect::<Vec<_>>(), [LENS]);
        }
    }
}

#[test]
fn tantrum_summons_one_drake_and_only_enhance_hits_an_enemy_follower() {
    for (pp, mode, cost) in [(2, "normal", 1), (3, "enhance_3", 3)] {
        let mut g = at_pp(&[TANTRUM], &[FIGHTER], &[], &[MAMMOTH], (pp, 10));
        assert_eq!(
            (
                play_available(&mut g, "normal"),
                play_available(&mut g, "enhance_3")
            ),
            (pp == 2, pp == 3)
        );
        play(&mut g, TANTRUM, mode, cost);
        let (drake, ally, foe) = (
            entity(&g, 0, DRAKE),
            entity(&g, 0, FIGHTER),
            entity(&g, 1, MAMMOTH),
        );
        assert_eq!(g.p(0).board.len(), 2);
        assert_eq!(stats(&g, drake), (1, 1, 1));
        assert_eq!(stats(&g, ally), (2, 2, 2));
        assert_eq!(stats(&g, foe), (10, if pp == 2 { 10 } else { 7 }, 10));
        let want = if pp == 2 {
            vec![]
        } else {
            vec![(Some(MAMMOTH), 3)]
        };
        assert_eq!(hits(&g), want);
        assert_eq!(leader_hp(&g), (12, 20));
    }
}

fn battler(g: &mut Engine) -> i64 {
    play(g, BATTLER, "normal", 5);
    let id = entity(g, 0, BATTLER);
    assert_eq!(stats(g, id), (6, 9, 9));
    assert_eq!(leader_hp(g), (15, 20));
    id
}

#[test]
fn battler_fanfare_heals_and_refunds_pp_after_an_eight_pp_play() {
    let mut unfunded = at_pp(&[BATTLER], &[], &[], &[MAMMOTH], (7, 10));
    assert!(!play_available(&mut unfunded, "normal"));
    let mut g = at_pp(&[BATTLER], &[], &[], &[MAMMOTH], (8, 10));
    let id = battler(&mut g);
    assert_eq!(g.find_unit(id).definition.cost, 8);
    assert_eq!((g.p(0).mana, g.p(0).max_mana), (3, 10));
    assert!(hand(&g).is_empty());
    let heals: Vec<_> = g
        .recorded_events
        .iter()
        .filter(|e| e.kind == "leader_healed")
        .map(|e| (e.seat, e.amount))
        .collect();
    assert_eq!(heals, [(0, Some(3))]);
}

#[test]
fn battler_paid_ep_and_sep_choose_only_another_allied_follower() {
    for sep in [false, true] {
        let mut g = at_pp(
            &[BATTLER],
            &[FIGHTER, HENRIETTE, LENS],
            &[],
            &[MAMMOTH],
            (8, 10),
        );
        let id = battler(&mut g);
        let (a, b) = (entity(&g, 0, FIGHTER), entity(&g, 0, HENRIETTE));
        let foe = entity(&g, 1, MAMMOTH);
        let amulet = entity(&g, 0, LENS);
        let cmd = if sep {
            Command::SuperEvolve {
                player_index: 0,
                unit_id: id,
            }
        } else {
            Command::Evolve {
                player_index: 0,
                unit_id: id,
            }
        };
        step(&mut g, cmd);
        choose_entities(
            &mut g,
            ChoiceKind::Board,
            1,
            &[a, b],
            if sep { b } else { a },
        );
        assert!(g.state.pending_choice.is_none());
        assert_eq!(
            points(&g),
            if sep {
                (1, 0, true, true)
            } else {
                (0, 1, true, false)
            }
        );
        assert_eq!(stats(&g, id), if sep { (9, 12, 12) } else { (8, 11, 11) });
        assert_eq!(stats(&g, a), if sep { (2, 2, 2) } else { (5, 5, 5) });
        assert_eq!(stats(&g, b), if sep { (6, 6, 6) } else { (3, 3, 3) });
        assert_eq!(stats(&g, foe), (10, 10, 10));
        assert_eq!(entity(&g, 0, LENS), amulet);
        assert_eq!(g.p(0).mana, 3);
        assert_eq!(leader_hp(&g), (15, 20));
    }
}

#[test]
fn jaw_discards_two_distinct_owned_hand_cards_and_hits_enemy_only() {
    let mut g = at_pp(
        &[JAW, LENS, BELL, HENRIETTE],
        &[FIGHTER],
        &[LENS],
        &[MAMMOTH],
        (5, 10),
    );
    let [_, lens, bell, kept]: [(i64, i64); 4] = hand(&g).try_into().unwrap();
    let foe_hand_id = g.p(1).hand[0].entity_id;
    step(
        &mut g,
        Command::PlayCard {
            player_index: 0,
            hand_index: 0,
            mode_id: "normal".into(),
        },
    );
    choose_entities(
        &mut g,
        ChoiceKind::Hand,
        2,
        &[lens.1, bell.1, kept.1],
        lens.1,
    );
    assert!(hits(&g).is_empty());
    assert_eq!(leader_hp(&g), (12, 20));
    choose_entities(&mut g, ChoiceKind::Hand, 2, &[bell.1, kept.1], bell.1);
    assert!(g.state.pending_choice.is_none());
    assert_eq!(g.p(0).mana, 2);
    assert_eq!(hand(&g), [kept]);
    assert_eq!(g.p(1).hand.len(), 1);
    assert_eq!(
        (g.p(1).hand[0].card_id(), g.p(1).hand[0].entity_id),
        (LENS, foe_hand_id)
    );
    let mut discarded: Vec<_> = g
        .recorded_events
        .iter()
        .filter(|e| e.kind == "card_discarded")
        .map(|e| (e.seat, e.card_id))
        .collect();
    discarded.sort_unstable();
    assert_eq!(discarded, [(0, Some(BELL)), (0, Some(LENS))]);
    let damage = hits(&g);
    assert_eq!(damage.len(), 2);
    assert!(damage.contains(&(None, 3)) && damage.contains(&(Some(MAMMOTH), 3)));
    assert_eq!(stats(&g, entity(&g, 1, MAMMOTH)), (10, 7, 10));
    assert_eq!(stats(&g, entity(&g, 0, FIGHTER)), (2, 2, 2));
    assert_eq!(leader_hp(&g), (12, 17));
}

#[test]
fn cave_ambush() {
    let mut g = position(&[CAVE], &[FIGHTER], &[LENS], &[MAMMOTH]);
    play(&mut g, CAVE, "normal", 5);
    let cave = entity(&g, 0, CAVE);
    let ally = entity(&g, 0, FIGHTER);
    let foe = entity(&g, 1, MAMMOTH);
    assert!(g.find_unit(cave).ambush_active);
    end(&mut g);
    let legal = g.legal_commands();
    assert!(legal.contains(&attack(1, foe, Some(ally))));
    assert!(!legal.contains(&attack(1, foe, Some(cave))));
    lens(&mut g, &[ally], ally);
    end(&mut g);
    assert!(g.find_unit(cave).ambush_active);
    g.recorded_events.clear();
    settled(&mut g, attack(0, cave, None));
    assert_eq!(hits(&g), [(None, 7)]);
    assert_eq!(leader_hp(&g), (12, 13));
    assert!(!g.find_unit(cave).ambush_active);
    end(&mut g);
    settled(&mut g, attack(1, foe, Some(cave)));
    assert!(g.try_find_board_entity(cave).is_none());
    assert_eq!(stats(&g, foe), (10, 3, 10));
}

#[test]
fn drake_intimidate() {
    let mut g = position(&[TANTRUM], &[FIGHTER], &[LENS], &[MAMMOTH]);
    play(&mut g, TANTRUM, "enhance_3", 3);
    let ally = entity(&g, 0, FIGHTER);
    let drake = entity(&g, 0, DRAKE);
    let foe = entity(&g, 1, MAMMOTH);
    assert_eq!(stats(&g, drake), (1, 1, 1));
    assert!(g.find_unit(drake).has_rt(Rt::Intimidate));
    end(&mut g);
    let legal = g.legal_commands();
    assert!(legal.contains(&attack(1, foe, Some(ally))));
    assert!(!legal.contains(&attack(1, foe, Some(drake))));
    lens(&mut g, &[ally, drake], drake);
    assert!(g.find_unit(drake).has_rt(Rt::Intimidate));
    assert!(!g.legal_commands().contains(&attack(1, foe, Some(drake))));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum History {
    Prior,
    Quiet,
    Current,
    Spell,
}

const HISTORIES: [History; 4] = [
    History::Prior,
    History::Quiet,
    History::Current,
    History::Spell,
];

fn with_history(subject: i64, history: History, entries: &[i64]) -> (Engine, Vec<i64>) {
    let mut hand = vec![subject];
    if history == History::Spell {
        hand.push(BLACK_FLAME);
    }
    let mut g = position(&hand, &[FIGHTER], entries, &[]);
    let fighter = entity(&g, 0, FIGHTER);
    if history == History::Prior {
        settled(&mut g, attack(0, fighter, None));
    } else if history == History::Spell {
        play(&mut g, BLACK_FLAME, "normal", 7);
        assert_eq!(hits(&g), [(None, 3)]);
    }
    end(&mut g);
    let mut ids = Vec::new();
    for &card in entries {
        play(&mut g, card, "normal", bundle().card(card).unwrap().cost);
        ids.push(entity(&g, 1, card));
    }
    end(&mut g);
    if history == History::Current {
        settled(&mut g, attack(0, fighter, None));
    }
    let attacks: Vec<_> = g
        .recorded_events
        .iter()
        .filter(|e| e.kind == "attack_declared")
        .map(|e| (e.seat, e.turn, e.card_id, e.target_zone))
        .collect();
    let (expected, face) = match history {
        History::Prior => (vec![(0, 19, Some(FIGHTER), Some("leader"))], 18),
        History::Quiet => (vec![], 20),
        History::Current => (vec![(0, 21, Some(FIGHTER), Some("leader"))], 18),
        History::Spell => (vec![], 17),
    };
    assert_eq!(attacks, expected);
    assert_eq!(leader_hp(&g), (12, face));
    g.recorded_events.clear();
    (g, ids)
}

#[test]
fn history_storm() {
    for history in HISTORIES {
        let (mut g, ids) = with_history(THIEF, history, &[MAMMOTH]);
        let before = leader_hp(&g);
        play(&mut g, THIEF, "normal", 1);
        let thief = entity(&g, 0, THIEF);
        let storm = history == History::Prior;
        assert_eq!(stats(&g, thief), (1, 1, 1));
        assert_eq!(g.find_unit(thief).has_rt(Rt::Storm), storm);
        let face = attack(0, thief, None);
        let legal = g.legal_commands();
        assert_eq!(legal.contains(&face), storm);
        assert_eq!(legal.contains(&attack(0, thief, Some(ids[0]))), storm);
        if storm {
            settled(&mut g, face);
            assert_eq!(hits(&g), [(None, 1)]);
        } else {
            assert!(hits(&g).is_empty());
        }
        assert_eq!(leader_hp(&g), (before.0, before.1 - i64::from(storm)));
    }
}

#[test]
fn thief_last_words() {
    let mut g = position(&[THIEF, THIEF], &[FIGHTER], &[], &[MAMMOTH, HENRIETTE]);
    let independent = hand(&g)[1];
    let fighter = entity(&g, 0, FIGHTER);
    let mammoth = entity(&g, 1, MAMMOTH);
    let henriette = entity(&g, 1, HENRIETTE);
    settled(&mut g, attack(0, fighter, None));
    play_index(&mut g, 0, "normal", 1);
    let original = entity(&g, 0, THIEF);
    assert_eq!(hand(&g), [independent]);
    end(&mut g);
    settled(&mut g, attack(1, mammoth, Some(original)));
    assert!(g.try_find_board_entity(original).is_none());
    let after = hand(&g);
    assert_eq!(after.len(), 2);
    assert_eq!(after[0], independent);
    let generated = after[1];
    assert_eq!(generated.0, THIEF);
    assert_ne!(generated.1, independent.1);
    assert_eq!(g.p(0).board.len(), 1);
    end(&mut g);
    assert_eq!(hand(&g)[1], generated);
    play_index(&mut g, 1, "normal", 1);
    let copy = entity(&g, 0, THIEF);
    assert_ne!(copy, original);
    assert!(g.find_unit(copy).has_rt(Rt::Storm));
    settled(&mut g, attack(0, copy, None));
    assert_eq!(g.p(1).health, 17);
    play_index(&mut g, 0, "normal", 1);
    let second = g
        .p(0)
        .board
        .iter()
        .find(|b| b.definition().card_id == THIEF && b.entity_id() != copy)
        .unwrap()
        .entity_id();
    assert_ne!(second, original);
    let kept = hand(&g);
    assert_eq!(kept.len(), 1);
    end(&mut g);
    settled(&mut g, attack(1, mammoth, Some(copy)));
    assert!(g.try_find_board_entity(copy).is_none());
    assert_eq!(hand(&g), kept);
    settled(&mut g, attack(1, henriette, Some(second)));
    assert!(g.try_find_board_entity(second).is_none());
    let final_hand = hand(&g);
    assert_eq!(final_hand.len(), 2);
    assert_eq!(final_hand[0], kept[0]);
    assert_eq!(final_hand[1].0, THIEF);
    assert_ne!(final_hand[1].1, generated.1);
}

fn rogue_fanfare(g: &mut Engine, foe: i64, history: History) -> i64 {
    let leaders = leader_hp(g);
    let fighter = entity(g, 0, FIGHTER);
    play(g, ROGUE, "normal", 5);
    let rogue = entity(g, 0, ROGUE);
    assert_eq!(stats(g, rogue), (4, 4, 4));
    assert_eq!(g.p(0).board.len(), 2);
    assert_eq!(stats(g, fighter), (2, 2, 2));
    let count = if history == History::Prior { 2 } else { 1 };
    assert_eq!(hits(g), vec![(Some(MAMMOTH), 4); count]);
    assert_eq!(stats(g, foe), (10, 10 - 4 * count as i64, 10));
    assert_eq!(leader_hp(g), leaders);
    rogue
}

#[test]
fn rogue_hits() {
    for history in HISTORIES {
        let (mut g, ids) = with_history(ROGUE, history, &[MAMMOTH]);
        rogue_fanfare(&mut g, ids[0], history);
    }
}

#[test]
fn rogue_paid() {
    for (super_evolve, history) in [false, true]
        .into_iter()
        .flat_map(|s| HISTORIES.map(|h| (s, h)))
    {
        let (mut g, ids) = with_history(ROGUE, history, &[MAMMOTH]);
        let rogue = rogue_fanfare(&mut g, ids[0], history);
        let before = (hand(&g), stats(&g, ids[0]), leader_hp(&g), g.p(0).mana);
        let cmd = if super_evolve {
            Command::SuperEvolve {
                player_index: 0,
                unit_id: rogue,
            }
        } else {
            Command::Evolve {
                player_index: 0,
                unit_id: rogue,
            }
        };
        g.recorded_events.clear();
        settled(&mut g, cmd);
        let (pt, body) = if super_evolve {
            ((1, 0, true, true), (7, 7, 7))
        } else {
            ((0, 1, true, false), (6, 6, 6))
        };
        assert_eq!((points(&g), stats(&g, rogue)), (pt, body));
        assert_eq!(
            (hand(&g), stats(&g, ids[0]), leader_hp(&g), g.p(0).mana),
            before
        );
        assert_eq!(g.p(0).board.len(), 3);
        assert!(!g.recorded_events.iter().any(|e| e.kind == "card_played"));
        let amb = entity(&g, 0, AMBUSHER);
        assert_eq!(stats(&g, amb), (1, 2, 2));
        assert!(g.find_unit(amb).has_rt(Rt::Storm));
        settled(&mut g, attack(0, amb, None));
        let damage = if history == History::Prior { 2 } else { 1 };
        assert_eq!(hits(&g), [(None, damage)]);
        assert_eq!(leader_hp(&g), (before.2 .0, before.2 .1 - damage));
        assert_eq!(stats(&g, amb), (damage, 2, 2));
        end(&mut g);
        assert_eq!(stats(&g, amb), (1, 2, 2));
    }
}

#[test]
fn effect_evolution() {
    for (card, net_cost, base, evolved) in [
        (BATTLER, 5, (6, 9, 9), (8, 11, 11)),
        (ROGUE, 5, (4, 4, 4), (6, 6, 6)),
    ] {
        let mut g = position(&[card], &[SCOUT], &[], &[]);
        play(&mut g, card, "normal", net_cost);
        let subject = entity(&g, 0, card);
        let scout = entity(&g, 0, SCOUT);
        assert_eq!(stats(&g, subject), base);
        g.recorded_events.clear();
        settled(&mut g, attack(0, scout, None));
        assert!(g.find_unit(subject).evolved && !g.find_unit(subject).super_evolved);
        assert_eq!(stats(&g, subject), evolved);
        assert_eq!(stats(&g, scout), (1, 3, 3));
        assert_eq!(points(&g), (1, 1, false, false));
        assert_eq!(g.p(0).board.len(), 2);
        assert_eq!(hits(&g), [(None, 1)]);
        let evolved: Vec<_> = g
            .recorded_events
            .iter()
            .filter(|e| e.kind == "follower_evolved")
            .map(|e| (e.seat, e.card_id))
            .collect();
        assert_eq!(evolved, [(0, Some(card))]);
    }
}

#[test]
fn ungia_order() {
    for history in HISTORIES {
        for entries in [[KIDS, MAMMOTH], [MAMMOTH, KIDS]] {
            let (mut g, ids) = with_history(UNGIA, history, &entries);
            let leaders = leader_hp(&g);
            let budget = if history == History::Prior { 6 } else { 3 };
            let kids_first = entries[0] == KIDS;
            let (kids, mammoth) = if kids_first {
                (ids[0], ids[1])
            } else {
                (ids[1], ids[0])
            };
            assert_eq!(stats(&g, kids), (2, 2, 2));
            assert_eq!(stats(&g, mammoth), (10, 10, 10));
            play(&mut g, UNGIA, "normal", 2);
            if kids_first {
                assert_eq!(hits(&g), [(Some(KIDS), 2), (Some(MAMMOTH), budget - 2)]);
                assert!(g.try_find_board_entity(kids).is_none());
                assert!(g
                    .p(1)
                    .graveyard
                    .iter()
                    .any(|c| c.entity_id == kids && c.definition.card_id == KIDS));
            } else {
                assert_eq!(hits(&g), [(Some(MAMMOTH), budget)]);
                assert_eq!(stats(&g, kids), (2, 2, 2));
            }
            assert_eq!(
                stats(&g, mammoth),
                (10, 10 - budget + if kids_first { 2 } else { 0 }, 10)
            );
            assert_eq!(stats(&g, entity(&g, 0, FIGHTER)), (2, 2, 2));
            assert_eq!(leader_hp(&g), leaders);
        }
    }
}

#[test]
fn ungia_empty() {
    for history in [History::Quiet, History::Prior] {
        let (mut g, _) = with_history(UNGIA, history, &[]);
        let leaders = leader_hp(&g);
        let ally = entity(&g, 0, FIGHTER);
        assert!(g.p(1).board.is_empty());
        play(&mut g, UNGIA, "normal", 2);
        assert!(hits(&g).is_empty());
        assert_eq!(stats(&g, ally), (2, 2, 2));
        assert_eq!(leader_hp(&g), leaders);
    }
}
