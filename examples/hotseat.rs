//! Internal JSON-lines adapter. Never serialize Engine, Command, or pending-choice state wholesale.
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use swb_core::bundle::{bundle, load_bundle, Card};
use swb_core::engine::{Engine, EngineError, GameConfig};
use swb_core::state::{BoardCard, Command, Phase};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Deck {
    class_id: i64,
    card_ids: Vec<i64>,
}

impl Deck {
    fn resolve(&self) -> Result<Vec<Card>, String> {
        if !(1..=7).contains(&self.class_id) || self.card_ids.len() != 40 {
            return Err("Invalid candidate deck class or size".into());
        }
        self.card_ids
            .iter()
            .map(|id| {
                let card = bundle()
                    .card(*id)
                    .ok_or_else(|| format!("Card {id} missing from candidate bundle"))?;
                if !card.is_collectible || ![0, self.class_id].contains(&card.class_id) {
                    return Err(format!(
                        "Card {id} is not collectible for this class in the candidate bundle"
                    ));
                }
                Ok(card)
            })
            .collect()
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Start { decks: [Deck; 2], seed: u64 },
    Ack,
    Act { option: usize },
}

struct Match {
    engine: Engine,
    issued: Vec<Command>,
}

fn decision(engine: &Engine) -> (i64, Phase, i64) {
    let seat = engine
        .state
        .pending_choice
        .as_ref()
        .map_or(engine.current_player(), |choice| choice.player_index);
    (seat, engine.state.phase, engine.turn())
}

fn board_card(card: &BoardCard) -> Value {
    let def = card.definition();
    match card {
        BoardCard::Unit(unit) => json!({
            "id": def.card_id, "name": &*def.name, "kind": "unit", "atk": unit.attack,
            "hp": unit.health, "evolved": unit.evolved, "super_evolved": unit.super_evolved,
            "keywords": unit.effective_keywords(),
        }),
        BoardCard::Amulet(amulet) => json!({
            "id": def.card_id, "name": &*def.name, "kind": "amulet", "countdown": amulet.countdown,
        }),
    }
}

fn public_view(engine: &Engine) -> Value {
    let (seat, phase, turn) = decision(engine);
    let finished = engine.terminated();
    let seats = engine.state.players.each_ref().map(|side| {
        let board: Vec<_> = (0..engine.cfg.max_board).map(|slot| side.board.get(slot).map(board_card)).collect();
        let crests: Vec<_> = side.emblems.iter().map(|crest| {
            let id = crest.source_card_id();
            json!({
                "source_card_id": id,
                "name": bundle().card(id).map(|card| &*card.name),
                "countdown": crest.countdown,
            })
        }).collect();
        let faiths: Vec<_> = side.faiths.iter().map(|faith| {
            let id = faith.source_card_id();
            json!({
                "source_card_id": id,
                "name": bundle().card(id).map(|card| &*card.name),
                "value": faith.value,
            })
        }).collect();
        json!({
            "class_id": side.class_id, "hp": side.health, "max_hp": side.max_health,
            "pp": side.mana, "max_pp": side.max_mana, "deck_count": side.deck.len(),
            "hand_count": side.hand.len(), "ep": side.evolution_points, "sep": side.super_evolution_points,
            "board": board, "crests": crests, "faiths": faiths,
        })
    });
    let mut view = json!({
        "seat": if finished { None } else { Some(seat) }, "phase": phase.as_str(), "turn": turn,
        "first_seat": engine.state.first_player, "winner": engine.state.winner, "seats": seats,
        "status": if finished { "finished" } else { "handoff" },
    });
    if let Some(end_reason) = engine.state.end_reason {
        view["end_reason"] = json!(end_reason);
    }
    view
}

fn board_label(engine: &Engine, seat: i64, entity: i64) -> String {
    let (slot, card) = engine
        .p(seat)
        .board
        .iter()
        .enumerate()
        .find(|(_, card)| card.entity_id() == entity)
        .expect("legal command board target");
    format!("{} (P{} / B{})", card.definition().name, seat + 1, slot + 1)
}

fn option_label(engine: &Engine, command: &Command) -> String {
    let seat = command.player_index();
    let hand = &engine.p(seat).hand;
    let hand_label = |slot: usize| format!("{} (H{})", hand[slot].definition.name, slot + 1);
    let board = |id| board_label(engine, seat, id);
    match command {
        Command::EndTurn { .. } => "End turn".into(),
        Command::UseExtraPP { .. } => "Use extra PP".into(),
        Command::PlayCard {
            hand_index,
            mode_id,
            ..
        } => {
            let slot = *hand_index as usize;
            if &**mode_id == "normal" {
                format!(
                    "Play {} / {} PP",
                    hand_label(slot),
                    hand[slot].current_cost()
                )
            } else {
                let mode = bundle()
                    .modes_for(hand[slot].card_id())
                    .iter()
                    .find(|mode| mode.mode_id == *mode_id)
                    .expect("legal command play mode");
                format!(
                    "Play {} / {} {} PP",
                    hand_label(slot),
                    mode.mode_type,
                    mode.cost
                )
            }
        }
        Command::Attack {
            attacker_id,
            target_id,
            ..
        } => {
            let target = target_id.map_or_else(
                || format!("P{} leader", 2 - seat),
                |id| board_label(engine, 1 - seat, id),
            );
            format!("Attack: {} -> {target}", board(*attacker_id))
        }
        Command::Evolve { unit_id, .. } => format!("Evolve {}", board(*unit_id)),
        Command::SuperEvolve { unit_id, .. } => format!("Super evolve {}", board(*unit_id)),
        Command::ActivateAmulet { amulet_id, .. } => format!("Activate {}", board(*amulet_id)),
        Command::BeginFusion {
            fusion_entity_id, ..
        } => {
            let slot = hand
                .iter()
                .position(|card| card.entity_id == *fusion_entity_id)
                .expect("legal fusion source");
            format!("Fuse into {}", hand_label(slot))
        }
        Command::Choose { option_id, .. } => {
            let request = engine
                .state
                .pending_choice
                .as_ref()
                .expect("legal choice request");
            let choice = request
                .options
                .iter()
                .find(|option| option.option_id == *option_id)
                .expect("legal choice option");
            if engine.state.phase == Phase::Mulligan {
                let mask: usize = option_id
                    .strip_prefix("mulligan:")
                    .expect("mulligan option")
                    .parse()
                    .expect("mulligan mask");
                let cards: Vec<_> = (0..hand.len())
                    .filter(|slot| mask & (1 << slot) != 0)
                    .map(hand_label)
                    .collect();
                return if cards.is_empty() {
                    "Keep all".into()
                } else {
                    format!("Replace {}", cards.join(", "))
                };
            }
            if let Some(player) = choice.leader_player_index {
                return format!("Player {} leader", player + 1);
            }
            if let Some(id) = choice.entity_id {
                if let Some(slot) = hand.iter().position(|card| card.entity_id == id) {
                    return format!("{} (H{})", choice.label, slot + 1);
                }
                for player in [seat, 1 - seat] {
                    if let Some(slot) = engine
                        .p(player)
                        .board
                        .iter()
                        .position(|card| card.entity_id() == id)
                    {
                        return format!("{} (P{} / B{})", choice.label, player + 1, slot + 1);
                    }
                }
            }
            choice.label.to_string()
        }
    }
}

fn reveal(engine: &mut Engine) -> (Vec<Command>, Value) {
    let issued = engine.legal_commands();
    let (seat, _, _) = decision(engine);
    assert!(
        !issued.is_empty() && issued.iter().all(|command| command.player_index() == seat),
        "invalid candidate decision set"
    );
    let mut view = public_view(engine);
    view["status"] = json!("decision");
    view["hand"] = json!(engine.p(seat).hand.iter().enumerate().map(|(slot, card)| json!({
        "id": card.card_id(), "name": &*card.definition.name, "slot": slot, "cost": card.current_cost(),
        "atk": card.attack(), "hp": card.life(), "keywords": card.effective_keywords(),
    })).collect::<Vec<_>>());
    view["options"] = json!(issued
        .iter()
        .enumerate()
        .map(|(index, command)| json!({
            "index": index, "label": option_label(engine, command),
        }))
        .collect::<Vec<_>>());
    if let Some(choice) = &engine.state.pending_choice {
        view["prompt"] = json!(&*choice.prompt);
    }
    (issued, view)
}

fn handle(game: &mut Option<Match>, request: Request) -> Result<Value, (&'static str, String)> {
    let input = |message: &str| ("invalid", message.to_string());
    if let Request::Start {
        decks: [a, b],
        seed,
    } = request
    {
        let resolve = |deck: &Deck| deck.resolve().map_err(|error| ("engine", error));
        let mut engine = Engine::new(
            resolve(&a)?,
            resolve(&b)?,
            a.class_id,
            b.class_id,
            seed,
            GameConfig::official(),
        );
        engine.reset(Some(seed));
        let view = public_view(&engine);
        *game = Some(Match {
            engine,
            issued: vec![],
        });
        return Ok(view);
    }
    let game = game.as_mut().ok_or_else(|| input("No match"))?;
    match request {
        Request::Ack if !game.engine.terminated() => {
            let mut next = game.engine.clone();
            let (issued, view) = reveal(&mut next);
            *game = Match {
                engine: next,
                issued,
            };
            Ok(view)
        }
        Request::Act { option } => {
            let command = game
                .issued
                .get(option)
                .ok_or_else(|| input("Option was not issued for this decision"))?;
            let mut next = game.engine.clone();
            next.apply(command);
            let (issued, view) = if decision(&next) == decision(&game.engine) && !next.terminated()
            {
                reveal(&mut next)
            } else {
                (vec![], public_view(&next))
            };
            // Only commit after both the candidate transition and the projection succeed.
            *game = Match {
                engine: next,
                issued,
            };
            Ok(view)
        }
        _ => Err(input("No decision to acknowledge")),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/data/bundle.json");
    load_bundle(path)?;
    std::panic::set_hook(Box::new(|_| {}));
    let mut output = io::stdout().lock();
    let mut game = None;
    for line in io::stdin().lock().lines() {
        let response = match serde_json::from_str::<Request>(&line?) {
            Err(error) => json!({"error": "invalid", "detail": error.to_string()}),
            Ok(request) => match catch_unwind(AssertUnwindSafe(|| handle(&mut game, request))) {
                Ok(Ok(view)) => json!({"view": view}),
                Ok(Err((kind, detail))) => json!({"error": kind, "detail": detail}),
                Err(error) => {
                    let detail = error
                        .downcast_ref::<EngineError>()
                        .map(ToString::to_string)
                        .or_else(|| error.downcast_ref::<String>().cloned())
                        .or_else(|| error.downcast_ref::<&str>().map(ToString::to_string));
                    json!({"error": "engine", "detail": detail.unwrap_or_else(|| "Unknown candidate panic".into())})
                }
            },
        };
        writeln!(output, "{response}")?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_candidate_transition_does_not_commit_state_or_options() {
        load_bundle(concat!(env!("CARGO_MANIFEST_DIR"), "/data/bundle.json")).unwrap();
        let mut game = None;
        let deck = || Deck {
            class_id: 4,
            card_ids: vec![10042310; 40],
        };
        handle(
            &mut game,
            Request::Start {
                decks: [deck(), deck()],
                seed: 17,
            },
        )
        .unwrap();
        let before = handle(&mut game, Request::Ack).unwrap();
        let original = game.as_ref().unwrap().issued[0].clone();
        let seat = original.player_index();
        // Inject a bad issued command to exercise the native error boundary.
        game.as_mut().unwrap().issued[0] = Command::Choose {
            player_index: seat,
            option_id: "bad".into(),
        };
        let failure = catch_unwind(AssertUnwindSafe(|| {
            handle(&mut game, Request::Act { option: 0 })
        }))
        .unwrap_err();
        assert!(matches!(
            failure.downcast_ref::<EngineError>(),
            Some(EngineError::Illegal(_))
        ));
        assert_eq!(game.as_ref().unwrap().issued.len(), 16);
        assert_eq!(handle(&mut game, Request::Ack).unwrap(), before);
        assert_eq!(
            handle(&mut game, Request::Act { option: 0 }).unwrap()["seat"],
            1 - seat
        );
    }
}
