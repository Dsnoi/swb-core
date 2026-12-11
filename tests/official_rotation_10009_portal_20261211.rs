use serde_json::json;
use swb_core::bundle::{bundle, load_bundle};
use swb_core::engine::Engine;
use swb_core::kw::Rt;
use swb_core::search::live::{build, LiveAmulet, LiveBoard, LiveSide, LiveSpec, LiveUnit};
use swb_core::state::{ChoiceKind, Command, DeckEntry};

// Frozen Japanese clauses and exact linked occurrences: rule-release/set10009-portal-followup.md.
const GRUNT: i64 = 10971110;
const DRONE: i64 = 10971120;
const DIMENSION: i64 = 10971310;
const BODYGUARD: i64 = 10972110;
const STRINGER: i64 = 10972120;
const CONFIDANT: i64 = 10973110;
const CUTTHROAT: i64 = 10974110;
const EYESEDEN: i64 = 10974120;
const PUPPET: i64 = 90071110;
const ENHANCED: i64 = 90071120;
const ANALYZE: i64 = 90071130;
const MYSTIC: i64 = 90071150;
const JAILER: i64 = 90074150;
const VISITOR: i64 = 11071120;
const TEARS: i64 = 10701310;
const LANCER: i64 = 10071120;
const ACE: i64 = 10874120;
const FIGHTER: i64 = 10001110;
const BELL: i64 = 10001120;
const LENS: i64 = 10001210;
const GOLIATH: i64 = 10001130;
const MAMMOTH: i64 = 10002120;
const IRON: i64 = 10071130;

fn fixture(mut me: LiveSide, opp: LiveSide) -> Engine {
    load_bundle(concat!(env!("CARGO_MANIFEST_DIR"), "/data/bundle.json")).unwrap();
    if me.deck.is_empty() {
        me.deck = vec![LENS, GOLIATH];
    }
    let mut game = build(&LiveSpec {
        seed: 17,
        first: 0,
        turn: Some(19),
        me: LiveSide {
            class_id: 7,
            hp: 12,
            pp: 10,
            max_pp: 10,
            evo: 1,
            super_evo: 1,
            turns_started: 10,
            ..me
        },
        opp: LiveSide {
            class_id: 7,
            hp: 16,
            max_pp: 9,
            turns_started: 9,
            ..opp
        },
    })
    .unwrap()
    .core;
    // LiveSpec only accepts an exact deck for the viewer. Seed the rival's
    // short deck here so its printed board Mammoths do not exceed the limit.
    let rival_deck = [LENS, BELL].map(|id| bundle().card(id).unwrap());
    game.pm(1).deck = rival_deck.into_iter().map(DeckEntry::plain).collect();
    game.deck_lists[1] = rival_deck.to_vec().into();
    let seats = [0, 1].map(|seat| {
        let p = game.p(seat);
        json!({"seat_class": 7, "hand": hand(&game, seat),
            "board": p.board.iter().map(|b| b.definition().card_id).collect::<Vec<_>>(),
            "deck": p.deck.iter().map(|d| d.card.card_id).collect::<Vec<_>>(),
            "opening": game.deck_lists[seat as usize].iter().map(|d| d.card_id).collect::<Vec<_>>()})
    });
    eprintln!(
        "RX10009P_INPUT {}",
        json!({"seed": 17, "turn": 19, "seats": seats})
    );
    game.record_events = true;
    game
}

fn unit(card: i64, atk: i64, hp: i64) -> LiveBoard {
    LiveBoard::Unit(LiveUnit {
        card,
        atk,
        hp,
        ..LiveUnit::default()
    })
}

fn lens() -> LiveBoard {
    LiveBoard::Amulet(LiveAmulet {
        card: LENS,
        ..LiveAmulet::default()
    })
}

#[track_caller]
fn step(game: &mut Engine, cmd: Command) {
    assert!(game.legal_commands().contains(&cmd), "{cmd:?}");
    game.apply(&cmd);
    assert!(!game.terminated(), "{cmd:?}");
}

fn settled(game: &Engine) {
    assert!(game.state.pending_choice.is_none(), "unexpected choice");
}

fn play(game: &mut Engine, card: i64) {
    let player_index = game.current_player();
    let hand_index = game
        .p(player_index)
        .hand
        .iter()
        .position(|h| h.card_id() == card)
        .unwrap_or_else(|| panic!("card {card} not in seat {player_index}'s hand"))
        as i64;
    step(
        game,
        Command::PlayCard {
            player_index,
            hand_index,
            mode_id: "normal".into(),
        },
    );
}

fn end(game: &mut Engine) {
    let player_index = game.current_player();
    step(game, Command::EndTurn { player_index });
    settled(game);
    assert_eq!(game.current_player(), 1 - player_index);
}

fn attack(game: &Engine, attacker_id: i64, target_id: Option<i64>) -> Command {
    Command::Attack {
        player_index: game.current_player(),
        attacker_id,
        target_id,
    }
}

fn strike(game: &mut Engine, attacker: i64, target: Option<i64>) {
    step(game, attack(game, attacker, target));
    settled(game);
}

fn evolve(game: &mut Engine, unit_id: i64, super_evolve: bool) {
    let player_index = game.current_player();
    let cmd = if super_evolve {
        Command::SuperEvolve {
            player_index,
            unit_id,
        }
    } else {
        Command::Evolve {
            player_index,
            unit_id,
        }
    };
    step(game, cmd);
    settled(game);
}

fn entities(game: &Engine, seat: i64, card: i64) -> Vec<i64> {
    game.p(seat)
        .board
        .iter()
        .filter(|b| b.definition().card_id == card)
        .map(|b| b.entity_id())
        .collect()
}

fn entity(game: &Engine, seat: i64, card: i64) -> i64 {
    let ids = entities(game, seat, card);
    assert_eq!(ids.len(), 1, "seat {seat}, card {card}");
    ids[0]
}

fn hand(game: &Engine, seat: i64) -> Vec<i64> {
    game.p(seat).hand.iter().map(|h| h.card_id()).collect()
}

fn deck(game: &Engine) -> Vec<i64> {
    game.p(0).deck.iter().map(|d| d.card.card_id).collect()
}

fn life(game: &Engine) -> (i64, i64) {
    (game.p(0).health, game.p(1).health)
}

fn points(game: &Engine) -> (i64, i64) {
    (game.p(0).evolution_points, game.p(0).super_evolution_points)
}

fn event_count(game: &Engine, seat: i64, kind: &str, card: i64) -> usize {
    game.recorded_events
        .iter()
        .filter(|e| e.kind == kind && e.seat == seat && e.card_id == Some(card))
        .count()
}

fn choose(game: &mut Engine, option_id: &str) {
    step(
        game,
        Command::Choose {
            player_index: game.current_player(),
            option_id: option_id.to_owned().into(),
        },
    );
    settled(game);
}

fn choose_entity(game: &mut Engine, expected: &[i64], selected: i64) {
    let req = game.state.pending_choice.as_ref().expect("target choice");
    assert_eq!(
        (req.player_index, req.target_count),
        (game.current_player(), 1)
    );
    let mut actual: Vec<_> = req.options.iter().map(|o| o.entity_id.unwrap()).collect();
    let mut expected = expected.to_vec();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
    let option = req
        .options
        .iter()
        .find(|o| o.entity_id == Some(selected))
        .unwrap()
        .option_id
        .clone();
    choose(game, &option);
}

fn highlander_fixture(card: i64, copies: usize) -> Engine {
    let mut initial = vec![LENS];
    initial.extend(vec![FIGHTER; copies]);
    let mut opening = initial.clone();
    opening.extend([card, MAMMOTH]);
    let mut game = fixture(
        LiveSide {
            hand: vec![card],
            deck: initial.clone(),
            deck_list: opening.clone(),
            board: vec![unit(MAMMOTH, 10, 10), lens()],
            ..LiveSide::default()
        },
        LiveSide {
            board: vec![unit(MAMMOTH, 10, 10), unit(MAMMOTH, 10, 10), lens()],
            ..LiveSide::default()
        },
    );
    end(&mut game);
    end(&mut game);
    assert_eq!(hand(&game, 0), [card, FIGHTER]);
    assert_eq!(event_count(&game, 0, "card_drawn", FIGHTER), 1);
    assert_eq!(deck(&game), initial[..initial.len() - 1]);
    assert_eq!(
        game.deck_lists[0]
            .iter()
            .map(|d| d.card_id)
            .collect::<Vec<_>>(),
        opening
    );
    game
}

fn highlander_damage(card: i64, cost: i64, damage: i64, heal: i64, copies: usize) -> Engine {
    let mut game = highlander_fixture(card, copies);
    let foes = entities(&game, 1, MAMMOTH);
    let ally = entity(&game, 0, MAMMOTH);
    let amulets = [entity(&game, 0, LENS), entity(&game, 1, LENS)];
    play(&mut game, card);
    assert_eq!(game.p(0).mana, 10 - cost);
    let unique = copies == 2;
    if unique {
        choose_entity(&mut game, &foes, foes[1]);
    } else {
        settled(&game);
    }
    assert_eq!(game.find_unit(foes[0]).health, 10);
    assert_eq!(
        game.find_unit(foes[1]).health,
        if unique { 10 - damage } else { 10 }
    );
    assert_eq!(game.find_unit(ally).health, 10);
    assert_eq!(life(&game), (if unique { 12 + heal } else { 12 }, 16));
    assert!(amulets
        .iter()
        .all(|&id| game.try_find_board_entity(id).is_some()));
    game
}

#[test]
fn grunt_checks_current_deck_for_targeted_five_but_always_has_rush() {
    for copies in [2, 3] {
        let mut game = highlander_damage(GRUNT, 1, 5, 0, copies);
        let grunt = entity(&game, 0, GRUNT);
        let foe = entities(&game, 1, MAMMOTH)[0];
        assert!(game.find_unit(grunt).has_rt(Rt::Rush));
        assert!(!game.legal_commands().contains(&attack(&game, grunt, None)));
        strike(&mut game, grunt, Some(foe));
        assert_eq!(game.find_unit(foe).health, 9);
        assert_eq!(life(&game), (12, 16));
    }
}

#[test]
fn bodyguard_checks_current_deck_for_targeted_four_and_owner_heal_but_always_wards() {
    for copies in [2, 3] {
        let mut game = highlander_damage(BODYGUARD, 4, 4, 4, copies);
        let guard = entity(&game, 0, BODYGUARD);
        let ally = entity(&game, 0, MAMMOTH);
        let foe = entities(&game, 1, MAMMOTH)[0];
        assert!(game.find_unit(guard).has_rt(Rt::Ward));
        end(&mut game);
        for protected in [None, Some(ally)] {
            assert!(!game
                .legal_commands()
                .contains(&attack(&game, foe, protected)));
        }
        strike(&mut game, foe, Some(guard));
        assert!(game.try_find_board_entity(guard).is_none());
        assert_eq!(game.find_unit(foe).health, 6);
    }
}

#[test]
fn confidant_destroys_the_selected_enemy_in_both_decks_but_only_singletons_grant_storm() {
    for copies in [2, 3] {
        let mut game = highlander_fixture(CONFIDANT, copies);
        let foes = entities(&game, 1, MAMMOTH);
        let before = game.p(0).board.clone();
        let enemy_lens = entity(&game, 1, LENS);
        play(&mut game, CONFIDANT);
        assert_eq!(game.p(0).mana, 5);
        choose_entity(&mut game, &foes, foes[1]);
        assert_eq!(entities(&game, 1, MAMMOTH), [foes[0]]);
        assert_eq!(game.find_unit(foes[0]).health, 10);
        assert!(game.p(1).graveyard.iter().any(|g| g.entity_id == foes[1]));
        assert_eq!(game.p(0).board[..before.len()], before);
        assert_eq!(entity(&game, 1, LENS), enemy_lens);
        assert_eq!(life(&game), (12, 16));
        let confidant = entity(&game, 0, CONFIDANT);
        assert_eq!(game.find_unit(confidant).has_rt(Rt::Storm), copies == 2);
        if copies == 2 {
            strike(&mut game, confidant, None);
            assert_eq!(life(&game), (12, 13));
        } else {
            assert!(!game
                .legal_commands()
                .contains(&attack(&game, confidant, None)));
            assert!(!game
                .legal_commands()
                .contains(&attack(&game, confidant, Some(foes[0]))));
        }
    }
}

fn analyze_placements(game: &Engine, draw_start: usize, drawn: &[i64]) -> Vec<i64> {
    let ids = entities(game, 0, ANALYZE);
    assert_eq!(ids.len(), drawn.len());
    assert_eq!(
        event_count(game, 0, "follower_summoned", ANALYZE),
        drawn.len()
    );
    assert_eq!(event_count(game, 0, "card_played", ANALYZE), 0);
    assert!(entities(game, 1, ANALYZE).is_empty());
    for &id in &ids {
        let artifact = game.find_unit(id);
        assert_eq!((artifact.attack, artifact.health), (1, 1));
    }
    let actual: Vec<_> = game.recorded_events[draw_start..]
        .iter()
        .filter(|e| e.kind == "card_drawn" && e.seat == 0)
        .map(|e| e.card_id.unwrap())
        .collect();
    assert_eq!(actual, drawn);
    assert!(!game
        .recorded_events
        .iter()
        .any(|e| e.kind == "card_drawn" && e.seat == 1));
    ids
}

#[test]
fn drone_fanfare_and_each_paid_evolution_place_an_analyze_that_draws_owner_top() {
    let mut game = fixture(
        LiveSide {
            hand: vec![DRONE],
            deck: vec![LENS, GOLIATH, BELL],
            ..LiveSide::default()
        },
        LiveSide::default(),
    );
    play(&mut game, DRONE);
    settled(&game);
    assert_eq!((game.p(0).mana, points(&game)), (6, (1, 1)));
    assert_eq!(hand(&game, 0), [BELL]);
    assert_eq!(deck(&game), [LENS, GOLIATH]);
    let first = analyze_placements(&game, 0, &[BELL])[0];
    let drone = entity(&game, 0, DRONE);
    for super_evolve in [false, true] {
        let mut paid = game.clone();
        evolve(&mut paid, drone, super_evolve);
        let follower = paid.find_unit(drone);
        assert!(follower.evolved || follower.super_evolved);
        assert_eq!(follower.super_evolved, super_evolve);
        assert_eq!(points(&paid), if super_evolve { (1, 0) } else { (0, 1) });
        assert_eq!(paid.p(0).mana, 6);
        assert_eq!(hand(&paid, 0), [BELL, GOLIATH]);
        assert_eq!(deck(&paid), [LENS]);
        let ids = analyze_placements(&paid, 0, &[BELL, GOLIATH]);
        assert!(ids.contains(&first));
        assert_ne!(ids[0], ids[1]);
    }
}

#[test]
fn drone_effect_evolution_from_cutthroat_does_not_repeat_fanfare() {
    let mut game = fixture(
        LiveSide {
            hand: vec![DRONE, CUTTHROAT],
            deck: vec![LENS, BELL, IRON],
            ..LiveSide::default()
        },
        LiveSide::default(),
    );
    play(&mut game, CUTTHROAT);
    let cutthroat = entity(&game, 0, CUTTHROAT);
    evolve(&mut game, cutthroat, false);
    assert_eq!(game.p(0).emblems.len(), 1);
    assert_eq!(game.p(0).emblems[0].source_card_id(), CUTTHROAT);
    assert_eq!(hand(&game, 0), [DRONE, IRON]);
    let draw_start = game.recorded_events.len();
    play(&mut game, DRONE);
    settled(&game);
    let drone = game.find_unit(entity(&game, 0, DRONE));
    assert!(drone.evolved && !drone.super_evolved);
    assert_eq!((drone.attack, drone.health), (5, 5));
    assert_eq!((game.p(0).mana, points(&game)), (5, (0, 1)));
    assert_eq!(hand(&game, 0), [IRON, BELL]);
    assert_eq!(deck(&game), [LENS]);
    analyze_placements(&game, draw_start, &[BELL]);
}

#[test]
fn dimension_sweep_hits_all_enemy_followers_including_aura_without_summoning() {
    let mut game = fixture(
        LiveSide {
            hand: vec![DIMENSION],
            board: vec![unit(MAMMOTH, 10, 10), lens()],
            ..LiveSide::default()
        },
        LiveSide {
            hand: vec![VISITOR],
            evo: 1,
            board: vec![unit(MAMMOTH, 10, 10), lens()],
            ..LiveSide::default()
        },
    );
    end(&mut game);
    play(&mut game, VISITOR);
    settled(&game);
    let enemy = entity(&game, 1, MAMMOTH);
    let visitor = entity(&game, 1, VISITOR);
    evolve(&mut game, visitor, false);
    assert_eq!(game.find_unit(visitor).health, 6);
    assert!(game.find_unit(visitor).has_rt(Rt::Aura));
    end(&mut game);
    let ally_board = game.p(0).board.clone();
    let enemy_board = game.p(1).board.clone();
    play(&mut game, DIMENSION);
    assert_eq!(game.p(0).mana, 4);
    let req = game.state.pending_choice.as_ref().expect("mode choice");
    assert_eq!(
        (req.player_index, req.target_count, req.choice_kind),
        (0, 1, ChoiceKind::Mode)
    );
    let mut modes: Vec<_> = req.options.iter().map(|o| &*o.option_id).collect();
    modes.sort_unstable();
    assert_eq!(
        modes,
        ["choose_one:damage_all", "choose_one:summon_artifacts"]
    );
    let mut summon = game.clone();
    choose(&mut summon, "choose_one:summon_artifacts");
    let mystics = entities(&summon, 0, MYSTIC);
    assert_eq!(mystics.len(), 2);
    assert_ne!(mystics[0], mystics[1]);
    assert_eq!(event_count(&summon, 0, "follower_summoned", MYSTIC), 2);
    assert_eq!(event_count(&summon, 0, "card_played", MYSTIC), 0);
    assert_eq!(summon.p(1).board, enemy_board);
    assert_eq!(life(&summon), (12, 16));
    let mut combat = summon.clone();
    end(&mut combat);
    assert!(!combat
        .legal_commands()
        .contains(&attack(&combat, enemy, None)));
    assert!(!combat.legal_commands().contains(&attack(
        &combat,
        enemy,
        Some(entity(&combat, 0, MAMMOTH))
    )));
    for id in mystics {
        let mystic = summon.find_unit(id);
        assert_eq!((mystic.attack, mystic.health), (4, 5));
        assert!(mystic.has_rt(Rt::Ward));
        assert!(combat
            .legal_commands()
            .contains(&attack(&combat, enemy, Some(id))));
    }

    choose(&mut game, "choose_one:damage_all");
    assert_eq!(game.p(0).board, ally_board);
    assert_eq!(life(&game), (12, 16));
    assert_eq!(game.find_unit(enemy).health, 5);
    assert_eq!(game.find_unit(visitor).health, 1);
    assert_eq!(game.p(1).board.len(), 3);
    assert_eq!(game.p(1).board[1], enemy_board[1]);
    let mut hits: Vec<_> = game
        .recorded_events
        .iter()
        .filter(|e| e.kind == "damage_applied")
        .map(|e| (e.target_seat, e.target_zone, e.target_card_id, e.amount))
        .collect();
    hits.sort_unstable();
    assert_eq!(
        hits,
        [MAMMOTH, VISITOR].map(|card| (Some(1), Some("board"), Some(card), Some(5)))
    );
}

#[test]
fn stringer_places_one_of_each_puppet_and_only_puppet_entries_ping_enemy_leader() {
    let mut game = fixture(
        LiveSide {
            hand: vec![STRINGER, BELL],
            ..LiveSide::default()
        },
        LiveSide {
            board: vec![unit(MAMMOTH, 10, 10)],
            ..LiveSide::default()
        },
    );
    let foe = entity(&game, 1, MAMMOTH);
    play(&mut game, STRINGER);
    settled(&game);
    assert_eq!(game.p(0).mana, 4);
    assert_eq!(game.p(0).board.len(), 3);
    assert_eq!(life(&game), (12, 14));
    let hits = |g: &Engine| {
        g.recorded_events
            .iter()
            .filter(|e| e.kind == "damage_applied")
            .map(|e| (e.target_seat, e.target_zone, e.amount))
            .collect::<Vec<_>>()
    };
    assert_eq!(hits(&game), [(Some(1), Some("leader"), Some(1)); 2]);
    for (card, stat) in [(PUPPET, 1), (ENHANCED, 3)] {
        let id = entity(&game, 0, card);
        assert_eq!(event_count(&game, 0, "follower_summoned", card), 1);
        assert_eq!(event_count(&game, 0, "card_played", card), 0);
        let token = game.find_unit(id);
        assert_eq!((token.attack, token.health), (stat, stat));
        assert!(token.has_rt(Rt::Rush));
        assert!(!game.legal_commands().contains(&attack(&game, id, None)));
        let mut combat = game.clone();
        strike(&mut combat, id, Some(foe));
        assert_eq!(combat.find_unit(foe).health, 10 - stat);
        assert_eq!(life(&combat), (12, 14));
    }
    let before = hits(&game);
    play(&mut game, BELL);
    settled(&game);
    assert_eq!(event_count(&game, 0, "card_played", BELL), 1);
    assert_eq!(hits(&game), before);
    assert_eq!(life(&game), (12, 14));
    let ids = [PUPPET, ENHANCED].map(|card| entity(&game, 0, card));
    end(&mut game);
    assert!(ids
        .iter()
        .all(|&id| game.try_find_board_entity(id).is_some()));
    end(&mut game);
    for (card, id) in [PUPPET, ENHANCED].into_iter().zip(ids) {
        assert!(game.try_find_board_entity(id).is_none());
        assert_eq!(event_count(&game, 0, "follower_destroyed", card), 1);
    }
    assert_eq!(life(&game), (12, 14));
}

#[test]
fn stringer_later_owned_puppet_play_pings_but_opposing_puppet_does_not() {
    let mut game = fixture(
        LiveSide {
            hand: vec![STRINGER, LANCER],
            ..LiveSide::default()
        },
        LiveSide {
            hand: vec![LANCER],
            ..LiveSide::default()
        },
    );
    play(&mut game, STRINGER);
    settled(&game);
    assert_eq!(life(&game), (12, 14));
    play(&mut game, LANCER);
    settled(&game);
    assert_eq!(hand(&game, 0), [ENHANCED]);
    assert_eq!(life(&game), (12, 14));
    play(&mut game, ENHANCED);
    settled(&game);
    assert_eq!(event_count(&game, 0, "card_played", ENHANCED), 1);
    assert_eq!(entities(&game, 0, ENHANCED).len(), 2);
    assert_eq!(life(&game), (12, 13));

    end(&mut game);
    play(&mut game, LANCER);
    settled(&game);
    assert!(hand(&game, 1).contains(&ENHANCED));
    play(&mut game, ENHANCED);
    settled(&game);
    assert_eq!(entities(&game, 1, ENHANCED).len(), 1);
    assert_eq!(event_count(&game, 1, "card_played", ENHANCED), 1);
    assert_eq!(life(&game), (12, 13));
}

fn eyeseden_fixture() -> Engine {
    fixture(
        LiveSide {
            hand: vec![EYESEDEN, DRONE, BELL],
            deck: vec![LENS, GOLIATH, FIGHTER],
            ..LiveSide::default()
        },
        LiveSide {
            hand: vec![DRONE, TEARS],
            board: vec![
                unit(MAMMOTH, 10, 10),
                unit(MAMMOTH, 10, 10),
                unit(GOLIATH, 4, 5),
                lens(),
            ],
            evo: 1,
            ..LiveSide::default()
        },
    )
}

fn enemy_followers(game: &Engine) -> Vec<i64> {
    game.p(1)
        .board
        .iter()
        .filter(|b| b.as_unit().is_some())
        .map(|b| b.entity_id())
        .collect()
}

fn one_enemy_destroyed(game: &Engine, before: &[i64], prior_deaths: usize, lens: i64) {
    let grave = &game.p(1).graveyard;
    assert_eq!(grave.len(), prior_deaths + 1);
    let destroyed = grave.last().unwrap().entity_id;
    assert!(before.contains(&destroyed));
    let remaining: Vec<_> = before
        .iter()
        .copied()
        .filter(|&id| id != destroyed)
        .collect();
    assert_eq!(enemy_followers(game), remaining);
    assert_eq!(entity(game, 1, LENS), lens);
    assert!(game.p(1).banished.is_empty());
}

#[test]
fn eyeseden_jailers_from_play_and_paid_sep_ward_and_heal_on_destruction_not_banish() {
    let mut game = eyeseden_fixture();
    let foes = enemy_followers(&game);
    let lens = entity(&game, 1, LENS);
    play(&mut game, EYESEDEN);
    settled(&game);
    assert_eq!((game.p(0).mana, points(&game)), (3, (1, 1)));
    let eyes = entity(&game, 0, EYESEDEN);
    let first = entity(&game, 0, JAILER);
    one_enemy_destroyed(&game, &foes, 0, lens);
    let remaining = enemy_followers(&game);
    let mut ordinary = game.clone();
    evolve(&mut ordinary, eyes, false);
    assert!(ordinary.find_unit(eyes).evolved && !ordinary.find_unit(eyes).super_evolved);
    assert_eq!(points(&ordinary), (0, 1));
    assert_eq!(entities(&ordinary, 0, JAILER), [first]);
    assert_eq!(enemy_followers(&ordinary), remaining);
    assert_eq!(ordinary.p(1).graveyard.len(), 1);
    evolve(&mut game, eyes, true);
    assert_eq!((game.p(0).mana, points(&game)), (3, (1, 0)));
    assert!(game.find_unit(eyes).super_evolved);
    let jailers = entities(&game, 0, JAILER);
    assert_eq!(jailers.len(), 2);
    assert!(jailers.contains(&first));
    assert_ne!(jailers[0], jailers[1]);
    assert_eq!(event_count(&game, 0, "follower_summoned", JAILER), 2);
    assert_eq!(event_count(&game, 0, "card_played", JAILER), 0);
    one_enemy_destroyed(&game, &remaining, 1, lens);
    for &id in &jailers {
        let jailer = game.find_unit(id);
        assert_eq!((jailer.attack, jailer.health), (3, 3));
        assert!(jailer.has_rt(Rt::Ward));
    }
    assert_eq!(life(&game), (12, 16));
    end(&mut game);
    let foe = enemy_followers(&game)[0];
    for target in [None, Some(eyes)] {
        assert!(!game.legal_commands().contains(&attack(&game, foe, target)));
    }
    let mut banish = game.clone();
    play(&mut banish, TEARS);
    choose_entity(&mut banish, &[eyes, jailers[0], jailers[1]], first);
    assert!(banish.try_find_board_entity(first).is_none());
    assert_eq!(
        banish
            .p(0)
            .banished
            .iter()
            .map(|g| g.card_id)
            .collect::<Vec<_>>(),
        [JAILER]
    );
    assert_eq!(event_count(&banish, 0, "follower_destroyed", JAILER), 0);
    assert_eq!(life(&banish), (12, 16));

    for id in jailers {
        let mut combat = game.clone();
        strike(&mut combat, foe, Some(id));
        assert!(combat.try_find_board_entity(id).is_none());
        assert!(combat.p(0).graveyard.iter().any(|g| g.entity_id == id));
        assert_eq!(event_count(&combat, 0, "follower_destroyed", JAILER), 1);
        assert_eq!(life(&combat), (14, 16));
    }
}

#[test]
fn eyeseden_destroys_one_enemy_only_on_its_owners_artifact_entry() {
    let mut game = eyeseden_fixture();
    let foes = enemy_followers(&game);
    let lens = entity(&game, 1, LENS);
    play(&mut game, EYESEDEN);
    settled(&game);
    one_enemy_destroyed(&game, &foes, 0, lens);
    let eyes = entity(&game, 0, EYESEDEN);
    let jailer = entity(&game, 0, JAILER);
    let enemy_board = game.p(1).board.clone();
    play(&mut game, BELL);
    settled(&game);
    assert_eq!(game.p(1).board, enemy_board);
    assert_eq!(game.p(1).graveyard.len(), 1);

    end(&mut game);
    let owners_board = game.p(0).board.clone();
    play(&mut game, DRONE);
    settled(&game);
    assert_eq!(entities(&game, 1, ANALYZE).len(), 1);
    assert_eq!(game.p(1).board.len(), 5);
    assert_eq!(game.p(1).board[..enemy_board.len()], enemy_board);
    assert_eq!(game.p(0).board, owners_board);
    assert!(game.p(0).graveyard.is_empty());
    assert_eq!(game.p(1).graveyard.len(), 1);
    end(&mut game);

    let owners_board = game.p(0).board.clone();
    let before = enemy_followers(&game);
    play(&mut game, DRONE);
    settled(&game);
    assert_eq!(game.p(0).mana, 6);
    assert_eq!(entities(&game, 0, ANALYZE).len(), 1);
    assert_eq!(event_count(&game, 0, "card_played", ANALYZE), 0);
    assert_eq!(game.p(0).board[..owners_board.len()], owners_board);
    one_enemy_destroyed(&game, &before, 1, lens);
    assert_eq!(game.p(1).board.len(), 4);
    assert_eq!(entity(&game, 0, JAILER), jailer);
    assert_eq!(entity(&game, 0, EYESEDEN), eyes);
    assert!(game.p(0).graveyard.is_empty() && game.p(1).banished.is_empty());
    assert_eq!(life(&game), (12, 16));
}

#[test]
fn eyeseden_destroys_on_artifact_hand_play_not_on_generation_into_hand() {
    let mut game = fixture(
        LiveSide {
            hand: vec![EYESEDEN, ACE],
            ..LiveSide::default()
        },
        LiveSide {
            board: vec![unit(MAMMOTH, 10, 10), unit(MAMMOTH, 10, 10), lens()],
            ..LiveSide::default()
        },
    );
    let lens = entity(&game, 1, LENS);
    let foes = enemy_followers(&game);
    play(&mut game, EYESEDEN);
    settled(&game);
    one_enemy_destroyed(&game, &foes, 0, lens);
    let before = enemy_followers(&game);
    play(&mut game, ACE);
    settled(&game);
    assert_eq!(hand(&game, 0), [ANALYZE]);
    assert_eq!(enemy_followers(&game), before);
    assert!(entities(&game, 0, ANALYZE).is_empty());
    play(&mut game, ANALYZE);
    settled(&game);
    assert_eq!(entities(&game, 0, ANALYZE).len(), 1);
    assert_eq!(event_count(&game, 0, "card_played", ANALYZE), 1);
    assert_eq!(hand(&game, 0), [GOLIATH]);
    one_enemy_destroyed(&game, &before, 1, lens);
    assert_eq!(life(&game), (12, 16));
}
