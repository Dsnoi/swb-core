use serde_json::json;
use swb_core::bundle::{load_bundle, Bundle};
use swb_core::engine::{Engine, EngineError};
use swb_core::env::guard;
use swb_core::fingerprint::Fp;
use swb_core::search::live::{build, LiveAmulet, LiveBoard, LiveSide, LiveSpec, LiveUnit};
use swb_core::state::{CardOrigin, Command, DeckEntry};

const DU: i64 = 11002110;
const SC: i64 = 11002210;
const NI: i64 = 11003210;
const EV: i64 = 90001210;
const MAM: i64 = 10002120;
const FIGHTER: i64 = 10001110;
const LENS: i64 = 10001210;
const GOLIATH: i64 = 10001130;
const COACH: i64 = 10022110;
const KNIGHT: i64 = 90021110;
const EDITH: i64 = 10862110;
const CURIOS: i64 = 11003110;
const ACE: i64 = 10874120;
const TEARS: i64 = 10701310;
const ALBION: i64 = 10804110;

fn bundle() -> &'static Bundle {
    load_bundle(concat!(env!("CARGO_MANIFEST_DIR"), "/data/bundle.json")).unwrap()
}

fn fixture(seed: u64, mut me: LiveSide, mut opp: LiveSide) -> Engine {
    bundle();
    if me.hp == 0 {
        me.hp = 20;
    }
    if opp.hp == 0 {
        opp.hp = 20;
    }
    me.max_pp = 10;
    me.turns_started = 10;
    me.evo = 2;
    me.super_evo = 2;
    opp.max_pp = 9;
    opp.turns_started = 9;
    let mut game = build(&LiveSpec {
        seed,
        first: 0,
        turn: Some(19),
        me,
        opp: opp.clone(),
    })
    .unwrap()
    .core;
    // LiveSpec hides the opponent deck. Supply only the declared Rotation copies before any test action.
    let cards: Vec<_> = opp
        .deck
        .iter()
        .map(|&i| bundle().card(i).unwrap())
        .collect();
    game.pm(1).deck = cards.iter().copied().map(DeckEntry::plain).collect();
    game.deck_lists[1] = cards.into();
    game.record_events = true;
    let side = |i: i64| {
        json!({"seat_class":game.player_classes[i as usize], "hand":hand(&game, i),
        "board":board(&game, i), "deck":deck(&game, i), "pp":game.p(i).mana, "hp":game.p(i).health})
    };
    eprintln!(
        "RX10010N_INPUT {}",
        json!({"seed":seed,"viewer":side(0),"opponent":side(1)})
    );
    game
}

fn unit(card: i64) -> LiveBoard {
    let c = bundle().card(card).unwrap();
    LiveBoard::Unit(LiveUnit {
        card,
        atk: c.attack.unwrap(),
        hp: c.life.unwrap(),
        ..LiveUnit::default()
    })
}

fn amulet(card: i64) -> LiveBoard {
    LiveBoard::Amulet(LiveAmulet {
        card,
        ..LiveAmulet::default()
    })
}

fn hand(g: &Engine, seat: i64) -> Vec<i64> {
    g.p(seat).hand.iter().map(|c| c.card_id()).collect()
}

fn board(g: &Engine, seat: i64) -> Vec<i64> {
    g.p(seat)
        .board
        .iter()
        .map(|c| c.definition().card_id)
        .collect()
}

fn deck(g: &Engine, seat: i64) -> Vec<i64> {
    g.p(seat).deck.iter().map(|d| d.card.card_id).collect()
}

fn entity(g: &Engine, seat: i64, card: i64) -> i64 {
    let matches: Vec<_> = g
        .p(seat)
        .board
        .iter()
        .filter(|b| b.definition().card_id == card)
        .collect();
    assert_eq!(matches.len(), 1, "seat {seat} card {card}");
    matches[0].entity_id()
}

fn play(seat: i64, index: i64) -> Command {
    Command::PlayCard {
        player_index: seat,
        hand_index: index,
        mode_id: "normal".into(),
    }
}

fn act(seat: i64, id: i64) -> Command {
    Command::ActivateAmulet {
        player_index: seat,
        amulet_id: id,
    }
}

fn step(g: &mut Engine, cmd: Command) {
    assert!(g.legal_commands().contains(&cmd), "{cmd:?}");
    g.apply(&cmd);
    assert!(!g.terminated(), "{cmd:?}");
}

fn settled(g: &mut Engine, cmd: Command) {
    step(g, cmd);
    assert!(g.state.pending_choice.is_none());
}

fn end(g: &mut Engine, seat: i64) {
    settled(g, Command::EndTurn { player_index: seat });
    assert_eq!(g.current_player(), 1 - seat);
}

fn reject(g: &mut Engine, cmd: Command) {
    assert!(!g.legal_commands().contains(&cmd), "offered {cmd:?}");
    let before = Fp { e: g }.fingerprint();
    let events = g.recorded_events.clone();
    assert!(
        matches!(guard(|| g.apply(&cmd)), Err(EngineError::Illegal(_))),
        "accepted {cmd:?}"
    );
    assert_eq!(Fp { e: g }.fingerprint(), before);
    assert_eq!(g.recorded_events, events);
}

fn pick(g: &mut Engine, seat: i64, mut expected: Vec<i64>, chosen: i64) {
    let p = g.state.pending_choice.as_ref().expect("choice missing");
    assert_eq!((p.player_index, p.target_count), (seat, 1));
    let mut got: Vec<_> = p
        .options
        .iter()
        .map(|o| {
            assert!(o.leader_player_index.is_none());
            o.entity_id.unwrap()
        })
        .collect();
    got.sort_unstable();
    expected.sort_unstable();
    assert_eq!(got, expected);
    let option_id = p
        .options
        .iter()
        .find(|o| o.entity_id == Some(chosen))
        .unwrap()
        .option_id
        .clone();
    settled(
        g,
        Command::Choose {
            player_index: seat,
            option_id,
        },
    );
}

fn evolve(sep: bool, id: i64) -> Command {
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
    }
}

fn points(g: &Engine) -> (i64, i64) {
    (g.p(0).evolution_points, g.p(0).super_evolution_points)
}

fn face(g: &Engine, id: i64, bonus: i64) {
    let u = g.find_unit(id);
    assert_eq!(
        (u.attack, u.health, u.evolved, u.super_evolved),
        (2 + bonus, 2 + bonus, bonus != 0, bonus == 3)
    );
}

fn visits(g: &Engine, kinds: &[&str]) -> Vec<(&'static str, i64, Option<i64>)> {
    g.recorded_events
        .iter()
        .filter(|e| kinds.contains(&e.kind))
        .map(|e| (e.kind, e.seat, e.card_id))
        .collect()
}

fn damage(g: &Engine) -> Vec<(Option<i64>, Option<&str>, Option<i64>, Option<i64>)> {
    g.recorded_events
        .iter()
        .filter(|e| e.kind == "damage_applied")
        .map(|e| (e.target_seat, e.target_zone, e.target_card_id, e.amount))
        .collect()
}

fn hit(g: &Engine, target: i64) {
    assert_eq!(damage(g), [(Some(1), Some("board"), Some(target), Some(2))]);
}

fn targeted(g: &mut Engine, cmd: Command, selected: i64, foes: &[i64]) {
    g.recorded_events.clear();
    step(g, cmd);
    assert!(visits(g, &["card_added_to_hand", "card_drawn"]).is_empty());
    assert!(damage(g).is_empty());
    pick(g, 0, foes.to_vec(), selected);
}

fn grant(g: &Engine, target: i64) -> i64 {
    hit(g, target);
    assert_eq!(
        visits(g, &["damage_applied", "card_added_to_hand", "card_drawn"])
            .iter()
            .map(|x| (x.0, x.1))
            .collect::<Vec<_>>(),
        [("damage_applied", 0), ("card_added_to_hand", 0)]
    );
    let c = g.p(0).hand.last().unwrap();
    assert_eq!(
        (c.card_id(), c.origin, c.current_cost()),
        (EV, CardOrigin::Token, 1)
    );
    c.entity_id
}

fn state(g: &Engine, who: i64, id: i64) -> (Option<i64>, i64, CardOrigin) {
    assert_eq!(g.try_entity_owner(id), Some(who));
    let a = g.try_find_board_entity(id).unwrap().as_amulet().unwrap();
    (a.countdown, a.clue_count, a.origin)
}

fn hand_ids(g: &Engine, seat: i64) -> Vec<i64> {
    g.p(seat).hand.iter().map(|c| c.entity_id).collect()
}

fn dunames_game(pp: i64, class_id: i64, hand: Vec<i64>, theirs: Vec<LiveBoard>) -> Engine {
    fixture(
        17,
        LiveSide {
            class_id,
            hp: 16,
            pp,
            hand,
            board: vec![unit(FIGHTER)],
            deck: vec![LENS, GOLIATH],
            ..Default::default()
        },
        LiveSide {
            class_id: 6,
            hp: 18,
            board: theirs,
            deck: vec![TEARS, MAM],
            ..Default::default()
        },
    )
}

fn enemies() -> Vec<LiveBoard> {
    vec![unit(MAM), unit(CURIOS), unit(EDITH), amulet(LENS)]
}

fn collateral(g: &Engine, before: &Engine) {
    assert_eq!(g.p(0).board[0], before.p(0).board[0]);
    assert_eq!(g.p(1).board[2..], before.p(1).board[2..]);
    assert_eq!((g.p(0).health, g.p(1).health), (16, 18));
    assert_eq!(deck(g, 0), deck(before, 0));
    assert_eq!(deck(g, 1), deck(before, 1));
    assert_eq!(g.p(1).hand, before.p(1).hand);
    assert!(g.p(1).graveyard.is_empty() && g.p(1).banished.is_empty());
}

#[test]
fn dunames_paid() {
    let mut g = dunames_game(2, 7, vec![DU], enemies());
    reject(&mut g, play(0, 0));
    g.pm(0).mana = 3; // Paired funding control; all cards and zones are unchanged.
    let before = g.clone();
    let (m, c) = (entity(&g, 1, MAM), entity(&g, 1, CURIOS));
    targeted(&mut g, play(0, 0), m, &[m, c]);
    let first = grant(&g, MAM);
    assert_eq!((g.p(0).mana, hand(&g, 0)), (0, vec![EV]));
    assert_ne!(first, before.p(0).hand[0].entity_id);
    assert_eq!((g.find_unit(m).health, g.find_unit(c).health), (8, 5));
    let id = entity(&g, 0, DU);
    face(&g, id, 0);
    for sep in [false, true] {
        let mut arm = g.clone();
        targeted(&mut arm, evolve(sep, id), c, &[m, c]);
        assert_ne!(grant(&arm, CURIOS), first);
        assert_eq!(hand(&arm, 0), [EV, EV]);
        assert_eq!((arm.find_unit(m).health, arm.find_unit(c).health), (8, 3));
        face(&arm, id, if sep { 3 } else { 2 });
        assert_eq!(points(&arm), if sep { (2, 1) } else { (1, 2) });
        collateral(&arm, &before);
    }
}

#[test]
fn dunames_effect_ep() {
    let mut g = dunames_game(5, 7, vec![ACE, DU], enemies());
    settled(&mut g, play(0, 0));
    let (m, c) = (entity(&g, 1, MAM), entity(&g, 1, CURIOS));
    targeted(&mut g, play(0, 0), m, &[m, c]);
    grant(&g, MAM);
    let (ace, du, ally) = (
        entity(&g, 0, ACE),
        entity(&g, 0, DU),
        entity(&g, 0, FIGHTER),
    );
    let before = g.clone();
    g.recorded_events.clear();
    step(&mut g, evolve(false, ace));
    pick(&mut g, 0, vec![du, ally], du);
    face(&g, du, 2);
    face(&g, ace, 2);
    assert_eq!(points(&g), (1, 2));
    assert_eq!(hand_ids(&g, 0), hand_ids(&before, 0));
    assert_eq!(hand(&g, 0), hand(&before, 0));
    assert_eq!(g.p(1).board, before.p(1).board);
    assert!(
        damage(&g).is_empty()
            && visits(&g, &["card_added_to_hand", "card_drawn", "card_burned"]).is_empty()
    );
    collateral(&g, &before);
}

#[test]
fn dunames_short() {
    for theirs in [vec![], vec![unit(EDITH)]] {
        let mut g = dunames_game(3, 7, vec![DU], theirs);
        let before = g.clone();
        settled(&mut g, play(0, 0));
        let du = entity(&g, 0, DU);
        face(&g, du, 0);
        assert_eq!(g.p(0).mana, 0);
        assert!(damage(&g).is_empty());
        eprintln!("short Fanfare (diagnostic): {:?}", hand(&g, 0));
        for sep in [false, true] {
            let mut arm = g.clone();
            arm.recorded_events.clear();
            settled(&mut arm, evolve(sep, du));
            face(&arm, du, if sep { 3 } else { 2 });
            assert_eq!(points(&arm), if sep { (2, 1) } else { (1, 2) });
            assert!(damage(&arm).is_empty());
            assert_eq!(arm.p(1).board, before.p(1).board);
            assert_eq!((arm.p(0).health, arm.p(1).health), (16, 18));
            eprintln!(
                "short evolution SEP={sep} (diagnostic): {:?}",
                hand(&arm, 0)
            );
        }
    }
}

#[test]
fn dunames_hand_cap() {
    let mut g = dunames_game(
        3,
        7,
        vec![DU, MAM, MAM, FIGHTER, FIGHTER, LENS, LENS, CURIOS, CURIOS],
        enemies(),
    );
    let (m, c) = (entity(&g, 1, MAM), entity(&g, 1, CURIOS));
    let keep = hand_ids(&g, 0)[1..].to_vec();
    let shadows = g.p(0).shadows;
    targeted(&mut g, play(0, 0), m, &[m, c]);
    grant(&g, MAM);
    let full = hand_ids(&g, 0);
    assert_eq!(
        (full.len(), &full[..8], g.p(0).shadows),
        (9, keep.as_slice(), shadows)
    );
    let du = entity(&g, 0, DU);
    targeted(&mut g, evolve(false, du), c, &[m, c]);
    hit(&g, CURIOS);
    assert_eq!(hand_ids(&g, 0), full);
    assert_eq!(g.p(0).shadows, shadows + 1);
    assert_eq!(
        visits(&g, &["card_burned", "card_drawn", "card_added_to_hand"]),
        [("card_burned", 0, Some(EV))]
    );
}

fn use_clue(g: &mut Engine, seat: i64, id: i64, card: i64, remaining: i64) {
    let before = g.clone();
    let top = *deck(&before, seat).last().expect("nonempty ACT deck");
    g.recorded_events.clear();
    settled(g, act(seat, id));
    assert_eq!(
        (g.p(seat).mana, g.p(seat).clues()),
        (before.p(seat).mana - 1, remaining)
    );
    assert_eq!(hand(g, seat), [hand(&before, seat), vec![top]].concat());
    assert_eq!(g.p(seat).deck.len() + 1, before.p(seat).deck.len());
    assert_eq!(g.p(seat).banished, before.p(seat).banished);
    assert_eq!(g.p(seat).health, before.p(seat).health);
    assert_eq!(g.p(1 - seat).hand, before.p(1 - seat).hand);
    assert_eq!(g.p(1 - seat).deck, before.p(1 - seat).deck);
    assert_eq!(g.p(1 - seat).board, before.p(1 - seat).board);
    let mut events = vec![
        ("amulet_activated", seat, Some(card)),
        ("card_drawn", seat, Some(top)),
    ];
    if remaining == 0 {
        assert!(g.try_find_board_entity(id).is_none());
        let dead = g.p(seat).graveyard.last().unwrap();
        assert_eq!((dead.entity_id, dead.definition.card_id), (id, card));
        events.push(("amulet_destroyed", seat, Some(card)));
    } else {
        assert_eq!(state(g, seat, id).1, remaining);
        assert_eq!(g.p(seat).graveyard, before.p(seat).graveyard);
    }
    assert_eq!(
        visits(
            g,
            &[
                "amulet_activated",
                "card_drawn",
                "amulet_destroyed",
                "leader_healed",
                "card_banished"
            ]
        ),
        events
    );
}

#[test]
fn dunames_token() {
    let mut g = dunames_game(4, 7, vec![DU], enemies());
    let (m, c) = (entity(&g, 1, MAM), entity(&g, 1, CURIOS));
    targeted(&mut g, play(0, 0), m, &[m, c]);
    grant(&g, MAM);
    g.recorded_events.clear();
    settled(&mut g, play(0, 0));
    let ev = entity(&g, 0, EV);
    assert_eq!(state(&g, 0, ev), (None, 1, CardOrigin::Token));
    assert_eq!(g.p(0).mana, 0);
    assert!(hand(&g, 0).is_empty() && visits(&g, &["card_drawn", "amulet_activated"]).is_empty());
    reject(&mut g, act(0, ev));
    end(&mut g, 0);
    end(&mut g, 1);
    assert_eq!(hand(&g, 0), [GOLIATH]);
    use_clue(&mut g, 0, ev, EV, 0);
    assert_eq!(hand(&g, 0), [GOLIATH, LENS]);
}

fn scene_game(seed: u64, pp: i64, theirs: Vec<LiveBoard>, hand: Vec<i64>) -> Engine {
    fixture(
        seed,
        LiveSide {
            class_id: 2,
            pp,
            hand: vec![SC],
            board: vec![unit(MAM)],
            deck: vec![FIGHTER, GOLIATH, GOLIATH, LENS],
            ..Default::default()
        },
        LiveSide {
            class_id: if theirs.contains(&unit(EDITH)) { 6 } else { 2 },
            hp: 16,
            hand,
            board: theirs,
            deck: vec![LENS, GOLIATH, GOLIATH, FIGHTER],
            ..Default::default()
        },
    )
}

#[test]
fn scene_countdown() {
    let mut full = fixture(
        17,
        LiveSide {
            class_id: 2,
            pp: 6,
            hand: vec![SC],
            board: vec![
                unit(FIGHTER),
                unit(FIGHTER),
                unit(MAM),
                amulet(LENS),
                amulet(LENS),
            ],
            ..Default::default()
        },
        LiveSide {
            class_id: 2,
            ..Default::default()
        },
    );
    reject(&mut full, play(0, 0));
    let mut g = scene_game(
        17,
        5,
        vec![unit(COACH), unit(MAM), unit(MAM), unit(FIGHTER)],
        vec![],
    );
    reject(&mut g, play(0, 0));
    g.pm(0).mana = 6;
    let ally = entity(&g, 0, MAM);
    let before = g.p(1).board.clone();
    settled(&mut g, play(0, 0));
    let sc = entity(&g, 0, SC);
    assert_eq!((g.p(0).mana, state(&g, 0, sc).0), (0, Some(3)));
    assert_eq!(g.p(1).board, before);
    for count in [3, 2, 1] {
        g.recorded_events.clear();
        end(&mut g, 0);
        assert_eq!(state(&g, 0, sc).0, Some(count));
        assert_eq!(
            g.p(1).banished.iter().filter(|c| c.card_id != EV).count(),
            (4 - count) as usize
        );
        assert_eq!(g.p(1).clues(), 4 - count);
        assert_eq!(
            visits(&g, &["amulet_entered"]),
            [("amulet_entered", 1, Some(EV))]
        );
        g.recorded_events.clear();
        end(&mut g, 1);
        assert!(visits(&g, &["card_banished", "amulet_entered"]).is_empty());
        if count > 1 {
            assert_eq!(state(&g, 0, sc).0, Some(count - 1));
        } else {
            assert!(g.try_find_board_entity(sc).is_none());
            assert_eq!(g.p(0).graveyard.last().unwrap().entity_id, sc);
            assert_eq!(
                visits(&g, &["amulet_destroyed"]),
                [("amulet_destroyed", 0, Some(SC))]
            );
        }
    }
    assert!(g.try_find_board_entity(ally).is_some());
    assert_eq!(
        g.p(1)
            .board
            .iter()
            .filter(|b| b.as_unit().is_some())
            .count(),
        1
    );
    let before = g.p(1).board.clone();
    g.recorded_events.clear();
    end(&mut g, 0);
    assert_eq!(g.p(1).board, before);
    assert!(visits(&g, &["card_banished", "amulet_entered"]).is_empty());
}

#[test]
fn scene_pool() {
    let mut picks = Vec::new();
    for seed in [17, 18, 19, 20, 21, 22, 23, 24] {
        let mut g = scene_game(seed, 6, vec![unit(COACH), amulet(LENS), unit(MAM)], vec![]);
        let lens = entity(&g, 1, LENS);
        settled(&mut g, play(0, 0));
        end(&mut g, 0);
        let b = &g.p(1).banished;
        assert_eq!(b.len(), 1);
        assert!([COACH, MAM].contains(&b[0].card_id));
        picks.push(b[0].card_id);
        assert!(g.try_find_board_entity(lens).is_some());
        assert_eq!(
            (board(&g, 0), g.p(0).health, g.p(1).health),
            (vec![MAM, SC], 20, 16)
        );
    }
    assert!(
        picks.contains(&COACH) && picks.contains(&MAM),
        "sample {picks:?}"
    );
    let mut g = scene_game(17, 6, vec![unit(EDITH), amulet(LENS)], vec![]);
    settled(&mut g, play(0, 0));
    end(&mut g, 0);
    assert_eq!(g.p(1).banished[0].card_id, EDITH);
    assert_eq!(board(&g, 1), [LENS, EV]);
}

#[test]
fn scene_token() {
    for merge in [false, true] {
        let fill = if merge {
            vec![unit(COACH), amulet(LENS)]
        } else {
            vec![
                unit(COACH),
                amulet(LENS),
                amulet(LENS),
                amulet(10503210),
                amulet(10002210),
            ]
        };
        // The merge branch starts with the recipient active on turn 19 and plays its own Clue.
        let (mut g, owner, recipient) = if merge {
            (
                fixture(
                    17,
                    LiveSide {
                        class_id: 2,
                        hp: 16,
                        pp: 1,
                        board: fill,
                        hand: vec![NI],
                        deck: vec![LENS, GOLIATH],
                        ..Default::default()
                    },
                    LiveSide {
                        class_id: 2,
                        hand: vec![SC],
                        board: vec![unit(MAM)],
                        deck: vec![LENS, FIGHTER],
                        ..Default::default()
                    },
                ),
                1,
                0,
            )
        } else {
            (scene_game(17, 6, fill, vec![]), 0, 1)
        };
        if merge {
            settled(&mut g, play(recipient, 0));
            end(&mut g, recipient);
        }
        let victim = entity(&g, recipient, COACH);
        if merge {
            let mut combat = g.clone();
            settled(
                &mut combat,
                Command::Attack {
                    player_index: owner,
                    attacker_id: entity(&g, owner, MAM),
                    target_id: Some(victim),
                },
            );
            assert_eq!(
                combat.p(recipient).graveyard.last().unwrap().entity_id,
                victim
            );
            assert!(board(&combat, recipient).contains(&KNIGHT));
        }
        settled(&mut g, play(owner, 0));
        let before = g.clone();
        g.recorded_events.clear();
        end(&mut g, owner);
        assert!(g.try_find_board_entity(victim).is_none());
        assert_eq!(g.p(recipient).banished[0].card_id, COACH);
        assert!(g.p(recipient).graveyard.is_empty());
        assert_eq!(g.p(recipient).shadows, before.p(recipient).shadows);
        assert!(!board(&g, recipient).contains(&KNIGHT));
        for other in &before.p(recipient).board {
            if ![COACH, NI].contains(&other.definition().card_id) {
                assert!(g.try_find_board_entity(other.entity_id()).is_some());
            }
        }
        let ev = entity(&g, recipient, EV);
        assert!(before.try_find_board_entity(ev).is_none());
        let clues = if merge { 2 } else { 1 };
        assert_eq!(state(&g, recipient, ev), (None, clues, CardOrigin::Token));
        let turn_top = if merge { GOLIATH } else { FIGHTER };
        let events = visits(
            &g,
            &[
                "card_banished",
                "amulet_entered",
                "turn_started",
                "card_drawn",
                "card_added_to_hand",
                "follower_destroyed",
            ],
        );
        if merge {
            assert_eq!(
                g.p(recipient)
                    .banished
                    .iter()
                    .map(|b| b.card_id)
                    .collect::<Vec<_>>(),
                [COACH, NI]
            );
            assert_eq!(g.p(recipient).health, 18);
            assert_eq!(
                events
                    .iter()
                    .filter(|r| r.2 != Some(NI))
                    .copied()
                    .collect::<Vec<_>>(),
                [
                    ("card_banished", recipient, Some(COACH)),
                    ("amulet_entered", recipient, Some(EV)),
                    ("turn_started", recipient, None),
                    ("card_drawn", recipient, Some(turn_top))
                ]
            );
        } else {
            assert_eq!(
                events,
                [
                    ("card_banished", recipient, Some(COACH)),
                    ("amulet_entered", recipient, Some(EV)),
                    ("turn_started", recipient, None),
                    ("card_drawn", recipient, Some(turn_top))
                ]
            );
        }
        assert_eq!(g.p(owner).board, before.p(owner).board);
        assert_eq!(g.p(owner).hand, before.p(owner).hand);
        assert_eq!(g.p(owner).deck, before.p(owner).deck);
        assert_eq!(hand(&g, recipient), [turn_top]);
        if !merge {
            let mut originator = g.clone();
            end(&mut originator, recipient);
            assert!(originator.p(owner).mana > 1);
            reject(&mut originator, act(owner, ev));
            reject(&mut g, act(owner, ev));
        }
        use_clue(&mut g, recipient, ev, EV, clues - 1);
    }
}

#[test]
fn niel_act() {
    let mut single = fixture(
        17,
        LiveSide {
            class_id: 2,
            hp: 16,
            pp: 0,
            hand: vec![NI],
            deck: vec![LENS],
            ..Default::default()
        },
        LiveSide {
            class_id: 2,
            hp: 17,
            ..Default::default()
        },
    );
    reject(&mut single, play(0, 0));
    single.pm(0).mana = 1;
    settled(&mut single, play(0, 0));
    let id = entity(&single, 0, NI);
    assert_eq!(state(&single, 0, id).1, 1);
    assert_eq!(
        (single.p(0).mana, single.p(0).health, hand(&single, 0)),
        (0, 16, vec![])
    );
    assert!(visits(&single, &["card_drawn", "leader_healed"]).is_empty());
    reject(&mut single, act(0, id));
    single.pm(0).mana = 1;
    use_clue(&mut single, 0, id, NI, 0);
    assert_eq!((single.p(0).deck.len(), single.p(1).health), (0, 17));

    let mut g = fixture(
        17,
        LiveSide {
            class_id: 2,
            hp: 16,
            pp: 5,
            hand: vec![NI, NI],
            deck: vec![LENS, GOLIATH, MAM],
            ..Default::default()
        },
        LiveSide {
            class_id: 2,
            hp: 17,
            deck: vec![FIGHTER],
            ..Default::default()
        },
    );
    settled(&mut g, play(0, 0));
    let old = entity(&g, 0, NI);
    settled(&mut g, play(0, 0));
    let id = entity(&g, 0, NI);
    assert_ne!(old, id);
    assert!(g.try_find_board_entity(old).is_none());
    assert_eq!(g.p(0).banished[0].card_id, NI);
    assert_eq!((state(&g, 0, id).1, g.p(0).health), (2, 18));
    use_clue(&mut g, 0, id, NI, 1);
    assert_eq!(g.p(0).mana, 2);
    reject(&mut g, act(0, id));
    end(&mut g, 0);
    end(&mut g, 1);
    use_clue(&mut g, 0, id, NI, 0);
    assert_eq!(hand(&g, 0), [MAM, GOLIATH, LENS]);
}

#[test]
fn niel_merge() {
    for prior in [false, true] {
        let mut g = fixture(
            17,
            LiveSide {
                class_id: 2,
                pp: 4,
                hp: 16,
                hand: if prior {
                    vec![NI, 11001110]
                } else {
                    vec![11001110]
                },
                ..Default::default()
            },
            LiveSide {
                class_id: 2,
                hp: 17,
                ..Default::default()
            },
        );
        let old = prior.then(|| {
            settled(&mut g, play(0, 0));
            entity(&g, 0, NI)
        });
        settled(&mut g, play(0, 0)); // Exias supplies the only Evidence, not an independent subject.
        assert_eq!(hand(&g, 0), [EV]);
        g.recorded_events.clear();
        settled(&mut g, play(0, 0));
        let ev = entity(&g, 0, EV);
        assert_eq!(
            state(&g, 0, ev),
            (None, 1 + i64::from(prior), CardOrigin::Token)
        );
        assert_eq!(
            (g.p(0).health, g.p(1).health),
            (if prior { 18 } else { 16 }, 17)
        );
        assert!(g.p(0).graveyard.is_empty() && g.p(0).shadows == 0);
        assert!(visits(&g, &["card_drawn", "amulet_destroyed"]).is_empty());
        let heals: Vec<_> = g
            .recorded_events
            .iter()
            .filter(|e| e.kind == "leader_healed")
            .map(|e| (e.seat, e.amount))
            .collect();
        if let Some(old) = old {
            assert!(g.try_find_board_entity(old).is_none());
            assert_eq!((g.p(0).banished.len(), g.p(0).banished[0].card_id), (1, NI));
            assert_eq!(heals, [(0, Some(2))]);
        } else {
            assert!(heals.is_empty() && g.p(0).banished.is_empty());
        }
    }
}

#[test]
fn niel_banish() {
    let mut g = fixture(
        17,
        LiveSide {
            class_id: 2,
            pp: 3,
            hp: 19,
            hand: vec![NI, LENS],
            ..Default::default()
        },
        LiveSide {
            class_id: 2,
            hp: 17,
            hand: vec![TEARS, ALBION],
            deck: vec![FIGHTER],
            ..Default::default()
        },
    );
    settled(&mut g, play(0, 0));
    settled(&mut g, play(0, 0));
    let (ni, lens) = (entity(&g, 0, NI), entity(&g, 0, LENS));
    end(&mut g, 0);
    let mut targeted = g.clone();
    step(&mut targeted, play(1, 0));
    pick(&mut targeted, 1, vec![lens], lens);
    assert_eq!(state(&targeted, 0, ni).1, 1);
    assert_eq!(targeted.p(0).health, 19);
    for amulets in [false, true] {
        let mut arm = g.clone();
        arm.recorded_events.clear();
        step(&mut arm, play(1, 1));
        let mode = if amulets {
            "choose_one:banish_amulets"
        } else {
            "choose_one:banish_followers"
        };
        settled(
            &mut arm,
            Command::Choose {
                player_index: 1,
                option_id: mode.into(),
            },
        );
        assert_eq!(
            (
                arm.try_find_board_entity(ni).is_none(),
                arm.p(0).health,
                arm.p(1).health
            ),
            (amulets, if amulets { 20 } else { 19 }, 17)
        );
        assert!(arm.p(0).graveyard.is_empty() && arm.p(0).shadows == 0);
        let removed: Vec<_> = arm.p(0).banished.iter().map(|b| b.card_id).collect();
        assert_eq!(removed, if amulets { vec![NI, LENS] } else { vec![] });
        let heals: Vec<_> = arm
            .recorded_events
            .iter()
            .filter(|e| e.kind == "leader_healed")
            .map(|e| (e.seat, e.amount))
            .collect();
        assert_eq!(heals, if amulets { vec![(0, Some(1))] } else { vec![] });
    }
}
