use serde_json::{json, Value};
use swb_core::bundle::{load_bundle, Bundle};
use swb_core::engine::Engine;
use swb_core::kw::Rt;
use swb_core::search::live::{build, LiveAmulet, LiveBoard, LiveSide, LiveSpec, LiveUnit};
use swb_core::state::{CardOrigin, Command, CostModifier};

const FIGHTER: i64 = 10001110;
const LOUPE: i64 = 10001210;
const MAMMOTH: i64 = 10002120;
const FIRE_LIZARD: i64 = 10041110;
const WORLD: i64 = 10503310;
const ROAR: i64 = 10542310;
const BUFF_FOLLOWER: i64 = 10902110;
const IDEAL: i64 = 11003210;
const MARAUDER: i64 = 11041110;
const ICE: i64 = 11041120;
const SCOUT: i64 = 11042120;
const MANIFEST: i64 = 11042310;
const SMUGGLER: i64 = 11042110;
const MUGGER: i64 = 11043110;
const BIRD: i64 = 11043310;
const LEIZAUT: i64 = 11044110;
const GILVA: i64 = 11044120;
const MOUSE: i64 = 11012110;
const EVIDENCE: i64 = 90001210;

fn cards() -> &'static Bundle {
    load_bundle(concat!(env!("CARGO_MANIFEST_DIR"), "/data/bundle.json")).unwrap()
}

fn fixture(mut me: LiveSide, mut opp: LiveSide) -> Engine {
    cards();
    me.class_id = 4;
    me.hp = 14;
    me.turns_started = 10;
    if me.max_pp == 0 {
        me.max_pp = 10;
    }
    if me.deck.is_empty() {
        me.deck = vec![MAMMOTH, FIGHTER];
    }
    opp.class_id = 4;
    if opp.hp == 0 {
        opp.hp = 20;
    }
    opp.max_pp = 9;
    opp.turns_started = 9;
    opp.deck_count = 2;
    if me.hand.contains(&EVIDENCE) || me.board.contains(&amulet(EVIDENCE)) {
        me.played = vec![MARAUDER];
        me.graveyard = vec![MARAUDER];
    }
    let mut game = build(&LiveSpec {
        seed: 17,
        first: 0,
        turn: Some(19),
        me,
        opp,
    })
    .unwrap()
    .core;
    assert_eq!(
        game.p(1)
            .deck
            .iter()
            .map(|e| e.card.card_id)
            .collect::<Vec<_>>(),
        [MAMMOTH; 2]
    );
    game.record_events = true;
    game
}

fn unit(card: i64) -> LiveBoard {
    let c = cards().card(card).unwrap();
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

fn entity(game: &Engine, seat: i64, card: i64) -> i64 {
    let mut matching = game
        .p(seat)
        .board
        .iter()
        .filter(|b| b.definition().card_id == card);
    let id = matching.next().unwrap().entity_id();
    assert!(matching.next().is_none());
    id
}

fn stats(game: &Engine, id: i64) -> [i64; 2] {
    let u = game.find_unit(id);
    [u.attack, u.health]
}

fn hand(game: &Engine) -> Vec<i64> {
    game.p(0).hand.iter().map(|h| h.card_id()).collect()
}

fn apply(game: &mut Engine, cmd: Command) {
    assert!(game.legal_commands().contains(&cmd), "{cmd:?}");
    game.apply(&cmd);
    assert!(!game.terminated());
}

fn settled(game: &mut Engine, cmd: Command) {
    apply(game, cmd);
    assert!(game.state.pending_choice.is_none());
}

fn play(card: i64, game: &Engine, mode: &str) -> Command {
    Command::PlayCard {
        player_index: 0,
        hand_index: hand(game).iter().position(|&c| c == card).unwrap() as i64,
        mode_id: mode.to_owned().into(),
    }
}

fn attack(seat: i64, id: i64, target: Option<i64>) -> Command {
    Command::Attack {
        player_index: seat,
        attacker_id: id,
        target_id: target,
    }
}

fn end(game: &mut Engine, seat: i64) {
    settled(game, Command::EndTurn { player_index: seat });
    assert_eq!(game.current_player(), 1 - seat);
}

fn choose(game: &mut Engine, option_id: &str) {
    apply(
        game,
        Command::Choose {
            player_index: 0,
            option_id: option_id.to_owned().into(),
        },
    );
}

fn hits(game: &Engine) -> Vec<[i64; 3]> {
    game.recorded_events
        .iter()
        .filter(|e| e.kind == "damage_applied")
        .map(|e| {
            [
                e.target_seat.unwrap(),
                e.target_card_id.unwrap_or(0),
                e.amount.unwrap(),
            ]
        })
        .collect()
}

fn row(case: &str, arm: &str, value: Value) {
    println!(
        "DRAGON {}",
        json!({"case": case, "arm": arm, "value": value})
    );
}

#[test]
fn rotation_dragon_icenewt() {
    for (pp, arm, offered, left, size, damage) in [
        (2, "unfunded", [false, false], 2, 0, 0),
        (6, "normal", [true, false], 3, 2, 1),
        (7, "enhance", [false, true], 0, 7, 3),
    ] {
        let mut game = fixture(
            LiveSide {
                pp,
                hand: vec![ICE],
                board: vec![unit(FIGHTER)],
                ..LiveSide::default()
            },
            LiveSide {
                board: vec![unit(MAMMOTH), amulet(LOUPE)],
                ..LiveSide::default()
            },
        );
        let normal = play(ICE, &game, "normal");
        let enhanced = play(ICE, &game, "enhance_7");
        let cmds = game.legal_commands();
        let actual_modes = [cmds.contains(&normal), cmds.contains(&enhanced)];
        assert_eq!(actual_modes, offered);
        if offered.iter().any(|&b| b) {
            settled(&mut game, if offered[1] { enhanced } else { normal });
        }
        let body = (size != 0).then(|| stats(&game, entity(&game, 0, ICE)));
        let health = game.find_unit(entity(&game, 1, MAMMOTH)).health;
        assert_eq!(game.p(0).mana, left);
        assert_eq!(body, (size != 0).then_some([size; 2]));
        assert_eq!(hits(&game), vec![[1, MAMMOTH, 3]; damage]);
        assert_eq!(health, 10 - damage as i64 * 3);
        assert_eq!([game.p(0).health, game.p(1).health], [14, 20]);
        assert_eq!(stats(&game, entity(&game, 0, FIGHTER)), [2, 2]);
        entity(&game, 1, LOUPE);
        row("ICE-PLAY", arm, json!([actual_modes, game.p(0).mana, body]));
        row("ICE-HITS", arm, json!([hits(&game), health]));
    }
    let mut game = fixture(
        LiveSide {
            pp: 7,
            hand: vec![ICE],
            ..LiveSide::default()
        },
        LiveSide {
            board: vec![amulet(LOUPE)],
            ..LiveSide::default()
        },
    );
    let command = play(ICE, &game, "enhance_7");
    settled(&mut game, command);
    let body = stats(&game, entity(&game, 0, ICE));
    let decoy = entity(&game, 1, LOUPE);
    assert_eq!(body, [7, 7]);
    assert!(hits(&game).is_empty());
    row(
        "ICE-EMPTY",
        "result",
        json!([
            body,
            hits(&game),
            game.entity_owner(decoy),
            game.p(1).health
        ]),
    );
}

#[test]
fn rotation_dragon_scout() {
    for (n, arm) in [(0, "none"), (1, "sole"), (2, "two")] {
        let mut board = vec![unit(FIGHTER)];
        if n != 2 {
            let LiveBoard::Unit(f) = &mut board[0] else {
                unreachable!()
            };
            (f.atk, f.hp, f.evolved) = (4, 4, true);
        }
        if n > 0 {
            board.push(unit(MUGGER));
        }
        let mut game = fixture(
            LiveSide {
                pp: 3,
                evo: 1,
                super_evo: 1,
                hand: vec![SCOUT],
                board,
                ..LiveSide::default()
            },
            LiveSide {
                hand: vec![FIRE_LIZARD],
                board: vec![unit(MAMMOTH)],
                ..LiveSide::default()
            },
        );
        let command = play(SCOUT, &game, "normal");
        settled(&mut game, command);
        let scout = entity(&game, 0, SCOUT);
        let fighter = entity(&game, 0, FIGHTER);
        let foe = entity(&game, 1, MAMMOTH);
        assert_eq!(stats(&game, scout), [1, 3]);
        assert_eq!(game.p(0).mana, 0);
        row(
            "SCO-PLAY",
            arm,
            json!([game.p(0).mana, stats(&game, scout)]),
        );
        end(&mut game, 0);
        let cmds = game.legal_commands();
        let before = [
            cmds.contains(&attack(1, foe, Some(fighter))),
            cmds.contains(&attack(1, foe, Some(scout))),
        ];
        assert_eq!(before, [true, false]);
        let index = game
            .p(1)
            .hand
            .iter()
            .position(|c| c.card_id() == FIRE_LIZARD)
            .unwrap();
        apply(
            &mut game,
            Command::PlayCard {
                player_index: 1,
                hand_index: index as i64,
                mode_id: "normal".into(),
            },
        );
        let request = game.state.pending_choice.as_ref().unwrap();
        let offered: Vec<_> = request
            .options
            .iter()
            .map(|o| o.entity_id.unwrap())
            .collect();
        assert!(offered.contains(&fighter) && !offered.contains(&scout));
        let option = request
            .options
            .iter()
            .find(|o| o.entity_id == Some(fighter))
            .unwrap()
            .option_id
            .clone();
        apply(
            &mut game,
            Command::Choose {
                player_index: 1,
                option_id: option,
            },
        );
        let lizard = entity(&game, 1, FIRE_LIZARD);
        end(&mut game, 1);
        game.recorded_events.clear();
        settled(&mut game, attack(0, scout, (n == 2).then_some(lizard)));
        let evolved: Vec<_> = game
            .recorded_events
            .iter()
            .filter(|e| e.kind == "follower_evolved")
            .map(|e| {
                assert_eq!(e.seat, 0);
                e.card_id.unwrap()
            })
            .collect();
        assert_eq!(evolved.len(), usize::from(n != 0));
        assert!(evolved
            .iter()
            .all(|&id| id == MUGGER || (n == 2 && id == FIGHTER)));
        for (card, base) in [(FIGHTER, [2, 1]), (MUGGER, [4, 4])] {
            if card == MUGGER && n == 0 {
                continue;
            }
            let id = entity(&game, 0, card);
            let selected = evolved.contains(&card);
            if card != FIGHTER || n == 2 {
                assert_eq!(game.find_unit(id).evolved, selected);
                assert_eq!(stats(&game, id), base.map(|s| s + 2 * i64::from(selected)));
            }
        }
        let points = [game.p(0).evolution_points, game.p(0).super_evolution_points];
        let ready = !game.p(0).evolved_this_turn;
        let self_evolved = game.find_unit(scout).evolved;
        assert_eq!(points, [1, 1]);
        assert!(ready && !self_evolved);
        if n != 2 {
            assert_eq!((game.p(1).health, stats(&game, foe)), (19, [10, 10]));
        } else {
            assert_eq!(stats(&game, scout), [1, 1]);
            assert_eq!(stats(&game, lizard), [2, 1]);
        }
        row(
            "SCO-STRIKE",
            arm,
            json!([
                evolved.len(),
                evolved.iter().all(|&id| [FIGHTER, MUGGER].contains(&id)),
                points,
                ready,
                self_evolved
            ]),
        );
        if n == 1 {
            let mug = entity(&game, 0, MUGGER);
            row(
                "MUG-EFFECT",
                "result",
                json!([
                    stats(&game, mug),
                    hits(&game),
                    game.state.pending_choice.is_some()
                ]),
            );
        }
        end(&mut game, 0);
        let after = game.legal_commands().contains(&attack(1, foe, Some(scout)));
        assert!(after);
        row(
            "SCO-AMBUSH",
            arm,
            json!([
                before,
                offered.contains(&fighter),
                offered.contains(&scout),
                after
            ]),
        );
    }
}

#[test]
fn rotation_dragon_mugger() {
    for (clues, sep, targets, cap, arm) in [
        (0, false, true, 6, "no_clue"),
        (2, false, true, 6, "ep"),
        (2, true, true, 6, "sep"),
        (1, false, false, 10, "cap_empty"),
    ] {
        let mut hand_cards = vec![MUGGER, LOUPE, FIGHTER, IDEAL];
        hand_cards.extend([IDEAL, EVIDENCE].into_iter().take(clues));
        let mut enemy = vec![amulet(LOUPE)];
        if targets {
            enemy.extend([unit(FIGHTER), unit(MAMMOTH)]);
        }
        let mut game = fixture(
            LiveSide {
                pp: 5,
                max_pp: cap,
                evo: 1,
                super_evo: 1,
                hand: hand_cards,
                board: vec![unit(FIGHTER)],
                ..LiveSide::default()
            },
            LiveSide {
                board: enemy,
                ..LiveSide::default()
            },
        );
        let cmd = play(IDEAL, &game, "normal");
        settled(&mut game, cmd);
        assert_eq!((game.p(0).mana, game.p(0).clues()), (4, 1));
        game.recorded_events.clear();
        let cmd = play(MUGGER, &game, "normal");
        settled(&mut game, cmd);
        let id = entity(&game, 0, MUGGER);
        let discarded: Vec<_> = game
            .recorded_events
            .iter()
            .filter(|e| e.kind == "card_discarded")
            .map(|e| e.card_id.unwrap())
            .collect();
        let retained = hand(&game);
        let mana = [game.p(0).mana, game.p(0).max_mana];
        assert_eq!(mana, [0, (cap + i64::from(clues > 0)).min(10)]);
        assert_eq!(stats(&game, id), [4, 4]);
        assert_eq!(discarded.len(), usize::from(clues > 0));
        assert!(discarded.iter().all(|&i| [IDEAL, EVIDENCE].contains(&i)));
        assert_eq!(retained.len(), 2 + clues.saturating_sub(1));
        assert!(retained.starts_with(&[LOUPE, FIGHTER]));
        assert_eq!(game.p(0).clues(), 1);
        row("MUG-PLAY", arm, json!([mana[0], stats(&game, id)]));
        row(
            "MUG-FANFARE",
            arm,
            json!([
                mana[1],
                discarded.len(),
                retained.len(),
                retained.starts_with(&[LOUPE, FIGHTER]),
                game.p(0).clues()
            ]),
        );
        apply(
            &mut game,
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
        let mut count = 0;
        if targets {
            let victim = entity(&game, 1, MAMMOTH);
            let foil = entity(&game, 1, FIGHTER);
            let req = game.state.pending_choice.as_ref().unwrap();
            count = req.options.len();
            assert_eq!(req.target_count, 1);
            assert_eq!(count, 2);
            assert!(req.options.iter().any(|o| o.entity_id == Some(foil)));
            let option = req
                .options
                .iter()
                .find(|o| o.entity_id == Some(victim))
                .unwrap()
                .option_id
                .clone();
            choose(&mut game, &option);
            assert_eq!(stats(&game, victim), [10, 6]);
            assert_eq!(stats(&game, foil), [2, 2]);
        }
        assert!(game.state.pending_choice.is_none());
        assert_eq!(hand(&game), retained);
        assert_eq!(
            hits(&game),
            if targets {
                vec![[1, MAMMOTH, 4]]
            } else {
                vec![]
            }
        );
        let points = [game.p(0).evolution_points, game.p(0).super_evolution_points];
        assert_eq!(points, if sep { [1, 0] } else { [0, 1] });
        row(
            "MUG-EVOLVE",
            arm,
            json!([count, hits(&game), points, hand(&game) == retained]),
        );
    }
}

const MODES: [&str; 4] = [
    "choose_one:summon_mouse",
    "choose_one:leftmost_attack",
    "choose_one:three_clues",
    "choose_one:random_damage",
];

fn bird_modes(game: &mut Engine, order: [usize; 2]) {
    let command = play(BIRD, game, "normal");
    apply(game, command);
    for (step, mode) in order.into_iter().enumerate() {
        let request = game.state.pending_choice.as_ref().unwrap();
        let mut ids: Vec<_> = request.options.iter().map(|o| &*o.option_id).collect();
        ids.sort_unstable();
        let mut expected: Vec<_> = MODES
            .iter()
            .enumerate()
            .filter(|&(i, _)| step == 0 || i != order[0])
            .map(|(_, &m)| m)
            .collect();
        expected.sort_unstable();
        assert_eq!(ids, expected);
        assert_eq!(request.target_count, 2);
        assert!(!request.allow_duplicate_targets);
        choose(game, MODES[mode]);
    }
    assert!(game.state.pending_choice.is_none());
}

#[test]
fn rotation_dragon_bird_links() {
    for first in 0..4 {
        for second in first + 1..4 {
            let mut game = fixture(
                LiveSide {
                    pp: 3,
                    hand: vec![BIRD],
                    board: vec![amulet(LOUPE), unit(MARAUDER), unit(FIGHTER), unit(ICE)],
                    ..LiveSide::default()
                },
                LiveSide {
                    board: vec![unit(MAMMOTH), amulet(LOUPE)],
                    ..LiveSide::default()
                },
            );
            bird_modes(&mut game, [first, second]);
            let selected = |mode| [first, second].contains(&mode);
            let stats_after = [MARAUDER, FIGHTER, ICE].map(|i| stats(&game, entity(&game, 0, i)));
            let b = i64::from(selected(1));
            assert_eq!(stats_after, [[1 + b, 1], [2 + b, 2], [2, 2]]);
            assert_eq!(game.p(0).mana, 0);
            assert_eq!(game.p(0).board.len(), 4 + usize::from(selected(0)));
            assert_eq!(hand(&game), vec![EVIDENCE; 3 * usize::from(selected(2))]);
            assert!(game.p(0).hand.iter().all(|h| h.origin == CardOrigin::Token));
            assert_eq!(hits(&game), vec![[1, MAMMOTH, 4]; usize::from(selected(3))]);
            let mouse = selected(0).then(|| entity(&game, 0, MOUSE));
            let rush = mouse.map(|id| {
                assert_eq!(stats(&game, id), [1, 1]);
                let foe = entity(&game, 1, MAMMOTH);
                let commands = game.legal_commands();
                let actual = [
                    commands.contains(&attack(0, id, Some(foe))),
                    commands.contains(&attack(0, id, None)),
                ];
                assert_eq!(actual, [true, false]);
                actual
            });
            row(
                "BIR-MODES",
                &format!("{first}{second}"),
                json!([
                    game.p(0).mana,
                    game.p(0).board.len(),
                    stats_after,
                    hand(&game),
                    hits(&game),
                    mouse.map(|i| stats(&game, i)),
                    rush
                ]),
            );
        }
    }
    for (board, arm, expected) in [
        (vec![], "zero", [1, 1]),
        (vec![unit(MARAUDER)], "one", [1, 1]),
        (vec![unit(MARAUDER), amulet(IDEAL)], "two", [3, 2]),
    ] {
        let mut game = fixture(
            LiveSide {
                pp: 3,
                hand: vec![BIRD],
                board,
                ..LiveSide::default()
            },
            LiveSide::default(),
        );
        bird_modes(&mut game, [2, 0]);
        let id = entity(&game, 0, MOUSE);
        assert_eq!(stats(&game, id), expected);
        row("BIR-MOUSE", arm, json!(stats(&game, id)));
    }
    let mut game = fixture(
        LiveSide {
            pp: 5,
            hand: vec![BIRD],
            deck: vec![MAMMOTH, LOUPE],
            ..LiveSide::default()
        },
        LiveSide {
            board: vec![unit(MAMMOTH)],
            ..LiveSide::default()
        },
    );
    bird_modes(&mut game, [2, 3]);
    observe_grant_act(&mut game, "BIR-ACT", 3);
}

#[test]
fn rotation_dragon_smuggler_exact_act() {
    let mut game = fixture(
        LiveSide {
            pp: 10,
            hand: vec![SMUGGLER],
            deck: vec![MAMMOTH, LOUPE],
            ..LiveSide::default()
        },
        LiveSide {
            board: vec![unit(FIGHTER), unit(MAMMOTH), amulet(LOUPE)],
            ..LiveSide::default()
        },
    );
    let command = play(SMUGGLER, &game, "normal");
    apply(&mut game, command);
    for card in [MAMMOTH, FIGHTER] {
        let id = entity(&game, 1, card);
        let req = game.state.pending_choice.as_ref().unwrap();
        assert_eq!(req.target_count, 2);
        assert_eq!(req.options.len(), if card == MAMMOTH { 2 } else { 1 });
        let option = req
            .options
            .iter()
            .find(|o| o.entity_id == Some(id))
            .unwrap()
            .option_id
            .clone();
        choose(&mut game, &option);
    }
    assert_eq!(game.p(0).mana, 3);
    assert!(game.state.pending_choice.is_none());
    assert_eq!(game.p(1).graveyard.len(), 2);
    observe_grant_act(&mut game, "SMU-ACT", 2);
}

fn observe_grant_act(game: &mut Engine, case: &str, count: usize) {
    let prior = game.p(0).hand.clone();
    let top = game.p(0).deck.last().unwrap().card.card_id;
    let grant = prior.last().unwrap();
    assert_eq!(grant.origin, CardOrigin::Token);
    assert!(prior.iter().all(|h| h.card_id() == EVIDENCE));
    assert_eq!(prior.len(), count);
    assert!(prior.iter().all(|h| h.origin == CardOrigin::Token));
    let sibling_count = count - 1;
    let opponent = game.p(1).clone();
    let generated_index = game.find_hand_card(0, grant.entity_id).unwrap();
    settled(
        game,
        Command::PlayCard {
            player_index: 0,
            hand_index: generated_index as i64,
            mode_id: "normal".into(),
        },
    );
    let id = entity(&game, 0, EVIDENCE);
    let before = [game.p(0).mana, game.p(0).clues()];
    let mut expected_deck = game.p(0).deck.clone();
    expected_deck.pop();
    settled(
        game,
        Command::ActivateAmulet {
            player_index: 0,
            amulet_id: id,
        },
    );
    assert_eq!(before, [if count == 3 { 1 } else { 2 }, 1]);
    assert_eq!([game.p(0).mana, game.p(0).clues()], [before[0] - 1, 0]);
    assert_eq!(game.p(0).hand[..sibling_count], prior[..sibling_count]);
    assert_eq!(game.p(0).deck, expected_deck);
    assert_eq!(
        (
            game.p(0).hand[sibling_count].card_id(),
            game.p(0).hand[sibling_count].origin
        ),
        (top, CardOrigin::Deck)
    );
    let destroyed = game.p(0).graveyard.last().unwrap();
    assert_eq!(
        (
            destroyed.entity_id,
            destroyed.definition.card_id,
            destroyed.owner
        ),
        (id, EVIDENCE, 0)
    );
    assert!(game.p(0).banished.is_empty());
    assert_eq!(game.p(1).deck, opponent.deck);
    assert_eq!(game.p(1).hand, opponent.hand);
    row(
        case,
        "result",
        json!([
            before,
            game.p(0).mana,
            game.p(0).clues(),
            hand(&game),
            top,
            destroyed.definition.card_id,
            destroyed.entity_id == id
        ]),
    );
}

#[test]
fn rotation_dragon_cost_filters() {
    for (clue, eligible, staged, arm) in [
        (false, true, false, "no_clue"),
        (true, true, false, "eligible"),
        (true, false, false, "no_match"),
        (true, true, true, "cost_diagnostic"),
    ] {
        let mut h = vec![MANIFEST, LOUPE];
        if clue {
            h.push(IDEAL);
        }
        let mut deck = vec![ROAR];
        if eligible {
            deck.push(WORLD);
        }
        let mut game = fixture(
            LiveSide {
                pp: 2,
                hand: h,
                deck,
                ..LiveSide::default()
            },
            LiveSide {
                board: if eligible {
                    vec![unit(MAMMOTH), amulet(LOUPE)]
                } else {
                    vec![amulet(LOUPE)]
                },
                ..LiveSide::default()
            },
        );
        if staged {
            stage_cost_boundary(&mut game);
        }
        let cmd = play(MANIFEST, &game, "normal");
        settled(&mut game, cmd);
        let remaining: Vec<_> = game.p(0).deck.iter().map(|d| d.card.card_id).collect();
        let mut remaining = remaining;
        remaining.sort_unstable();
        let mut expected = vec![ROAR];
        if eligible && !clue {
            expected.insert(0, WORLD);
        }
        assert_eq!(remaining, expected);
        assert_eq!(
            hand(&game),
            if eligible && clue {
                vec![LOUPE, WORLD]
            } else {
                vec![LOUPE]
            }
        );
        let discards: Vec<_> = game
            .recorded_events
            .iter()
            .filter(|e| e.kind == "card_discarded")
            .map(|e| e.card_id.unwrap())
            .collect();
        assert_eq!(discards, vec![IDEAL; usize::from(clue)]);
        row(
            "MAN-FILTER",
            arm,
            json!([
                game.p(0).mana,
                hits(&game),
                discards,
                hand(&game),
                remaining,
                game.p(0)
                    .hand
                    .iter()
                    .find(|c| c.card_id() == WORLD)
                    .map(|c| c.current_cost())
            ]),
        );
    }
    for (n, staged, arm) in [
        (0, false, "no_clue"),
        (1, false, "one"),
        (2, false, "two"),
        (2, true, "cost_diagnostic"),
    ] {
        let mut h = vec![LEIZAUT, LOUPE];
        h.extend([IDEAL, EVIDENCE].into_iter().take(n));
        let mut mammoth = unit(MAMMOTH);
        let LiveBoard::Unit(ref mut m) = mammoth else {
            unreachable!()
        };
        // Project earlier EP (+2/+2) and two eligible +3/+3 buffs.
        (m.atk, m.hp, m.evolved) = (18, 18, true);
        let mut game = fixture(
            LiveSide {
                pp: 10,
                hand: h,
                deck: vec![ROAR, WORLD, MAMMOTH, FIGHTER, LOUPE, ROAR],
                ..LiveSide::default()
            },
            LiveSide {
                board: vec![mammoth, amulet(LOUPE)],
                played: vec![MAMMOTH, BUFF_FOLLOWER, BUFF_FOLLOWER],
                graveyard: vec![BUFF_FOLLOWER, BUFF_FOLLOWER],
                ..LiveSide::default()
            },
        );
        if staged {
            stage_cost_boundary(&mut game);
        }
        let cmd = play(LEIZAUT, &game, "normal");
        settled(&mut game, cmd);
        let id = entity(&game, 0, LEIZAUT);
        let mut banished: Vec<_> = game.p(0).banished.iter().map(|d| d.card_id).collect();
        banished.sort_unstable();
        let mut deck: Vec<_> = game.p(0).deck.iter().map(|d| d.card.card_id).collect();
        deck.sort_unstable();
        let mut discarded: Vec<_> = game
            .recorded_events
            .iter()
            .filter(|e| e.kind == "card_discarded")
            .map(|e| e.card_id.unwrap())
            .collect();
        discarded.sort_unstable();
        assert_eq!(banished, [FIGHTER, LOUPE, ROAR, ROAR]);
        assert_eq!(deck, [MAMMOTH, WORLD]);
        assert_eq!(hand(&game), [LOUPE]);
        assert_eq!(stats(&game, id), [8, 10]);
        assert!(game.find_unit(id).has_rt(Rt::Storm));
        assert_eq!(
            game.p(0)
                .deck
                .iter()
                .find(|d| d.card.card_id == WORLD)
                .unwrap()
                .cost(),
            if staged { 4 } else { 5 }
        );
        row(
            "LEI-FILTER",
            arm,
            json!([
                game.p(0).mana,
                stats(&game, id),
                banished,
                deck,
                discarded,
                hits(&game),
                hand(&game),
                stats(&game, entity(&game, 1, MAMMOTH))[1],
                game.p(0)
                    .deck
                    .iter()
                    .find(|d| d.card.card_id == WORLD)
                    .unwrap()
                    .cost()
            ]),
        );
        settled(&mut game, attack(0, id, None));
        row(
            "LEI-STORM",
            arm,
            json!([game.p(1).health, game.find_unit(id).has_rt(Rt::Storm)]),
        );
    }
}

fn stage_cost_boundary(game: &mut Engine) {
    // Late-game projection: costs are fixture inputs, not proof of an acquisition route.
    for (index, entry) in game.pm(0).deck.iter_mut().enumerate() {
        let (mode, cost) = match entry.card.card_id {
            ROAR => ("add", 5),
            WORLD => ("subtract", 4),
            _ => continue,
        };
        entry
            .mods
            .get_or_insert_with(Default::default)
            .cost_modifiers
            .push(CostModifier {
                modifier_id: 1000 + index as i64,
                mode,
                amount: 1,
                duration: "permanent",
                expires_for_player: None,
            });
        assert_eq!(entry.cost(), cost);
    }
}

#[test]
fn rotation_dragon_gilva_paid() {
    let mut game = fixture(
        LiveSide {
            pp: 6,
            evo: 1,
            super_evo: 1,
            hand: vec![GILVA],
            board: vec![unit(FIGHTER)],
            ..LiveSide::default()
        },
        LiveSide {
            hp: 17,
            board: vec![unit(FIGHTER), unit(MAMMOTH), amulet(LOUPE)],
            ..LiveSide::default()
        },
    );
    let cmd = play(GILVA, &game, "normal");
    settled(&mut game, cmd);
    let id = entity(&game, 0, GILVA);
    let foe = entity(&game, 1, MAMMOTH);
    let ally = entity(&game, 0, FIGHTER);
    let opponent_hp = game.p(1).health;
    assert_eq!(stats(&game, id), [4, 4]);
    row(
        "GIL-PLAY",
        "result",
        json!([
            game.p(0).mana,
            stats(&game, id),
            game.p(1).max_health,
            opponent_hp,
            hits(&game)
        ]),
    );
    for (sep, arm) in [(false, "ep"), (true, "sep")] {
        let mut game = game.clone();
        let kw = |g: &Engine| {
            [
                g.find_unit(id).has_rt(Rt::Storm),
                g.find_unit(id).has_rt(Rt::Ward),
            ]
        };
        let before = kw(&game);
        let face = attack(0, id, None);
        assert!(!game.legal_commands().contains(&face));
        settled(
            &mut game,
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
        let can_face = game.legal_commands().contains(&face);
        if can_face {
            settled(&mut game, face);
        }
        let hp = game.p(1).health;
        end(&mut game, 0);
        let cmds = game.legal_commands();
        let enemy_mask = [
            cmds.contains(&attack(1, foe, None)),
            cmds.contains(&attack(1, foe, Some(ally))),
            cmds.contains(&attack(1, foe, Some(id))),
        ];
        row(
            "GIL-PAID",
            arm,
            json!([
                before,
                kw(&game),
                stats(&game, id),
                can_face,
                hp,
                enemy_mask
            ]),
        );
    }
}
