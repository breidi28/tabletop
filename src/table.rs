//! The shared table. It moves pieces around and hides what players must not see; it knows no game rules.

use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::games;

pub const WIDTH: f64 = 1600.0;
pub const HEIGHT: f64 = 1000.0;
const MAX_PLAYERS: usize = 8;

#[derive(Clone, Default, Serialize)]
pub struct Item {
    pub id: u32,
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rot: u16,
    pub up: bool,
    pub label: String,
    pub color: String,
    pub locked: bool,
    pub owner: Option<usize>,
    /// Index of the pile a card came from.
    #[serde(skip)]
    pub home: Option<usize>,
}

pub struct Pile {
    pub name: &'static str,
    pub back: &'static str,
    pub x: f64,
    pub y: f64,
    pub cards: Vec<Item>,
}

pub struct Player {
    token: String,
    pub name: String,
    pub score: i64,
    pub online: u32,
}

#[derive(Default)]
pub struct Table {
    pub game: &'static str,
    pub score_name: &'static str,
    pub start_score: i64,
    pub items: Vec<Item>,
    pub piles: Vec<Pile>,
    pub players: Vec<Player>,
    log: Vec<String>,
    next_id: u32,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Move { id: u32, x: f64, y: f64 },
    Flip { id: u32 },
    Rotate { id: u32 },
    Roll { id: u32 },
    Take { id: u32 },
    Play { id: u32, x: f64, y: f64, up: bool },
    Give { id: u32, to: usize },
    Return { id: u32 },
    Draw { pile: usize },
    Reveal { pile: usize },
    Deal { pile: usize, n: usize },
    Shuffle { pile: usize },
    Collect { pile: usize },
    Score { player: usize, delta: i64 },
    Load { game: String },
}

impl Table {
    pub fn new() -> Self {
        let mut t = Table::default();
        games::load(&mut t, "cards");
        t
    }

    /// Returns the seat for this token, creating one for a new player.
    pub fn join(&mut self, token: &str, name: &str) -> Option<usize> {
        if token.len() < 16 || token.len() > 64 {
            return None;
        }
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(20).collect();
        let seat = match self.players.iter().position(|p| p.token == token) {
            Some(i) => i,
            None if self.players.len() < MAX_PLAYERS => {
                self.players.push(Player {
                    token: token.into(),
                    name: format!("Player {}", self.players.len() + 1),
                    score: self.start_score,
                    online: 0,
                });
                self.players.len() - 1
            }
            None => return None,
        };
        if !name.is_empty() {
            self.players[seat].name = name;
        }
        self.players[seat].online += 1;
        Some(seat)
    }

    pub fn leave(&mut self, seat: usize) {
        self.players[seat].online -= 1;
    }

    /// A card gets a new id whenever it changes place, so nobody can follow it by id.
    pub fn fresh_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// The item's position in `items`, if this player may touch it.
    fn find(&self, seat: usize, id: u32) -> Option<usize> {
        self.items
            .iter()
            .position(|i| i.id == id && !i.locked && i.owner.is_none_or(|o| o == seat))
    }

    pub fn shuffle(&mut self, pile: usize) {
        let mut cards = std::mem::take(&mut self.piles[pile].cards);
        cards.shuffle(&mut rand::rng());
        for c in &mut cards {
            c.id = self.fresh_id();
        }
        self.piles[pile].cards = cards;
    }

    /// Takes the top card of a pile and puts it on the table or in a hand.
    fn draw(&mut self, pile: usize, owner: Option<usize>) -> bool {
        let Some(mut card) = self.piles.get_mut(pile).and_then(|p| p.cards.pop()) else {
            return false;
        };
        card.id = self.fresh_id();
        card.owner = owner;
        card.up = true;
        card.x = self.piles[pile].x + card.w + 15.0;
        card.y = self.piles[pile].y;
        self.items.push(card);
        true
    }

    fn put_back(&mut self, index: usize) {
        let mut card = self.items.remove(index);
        let Some(home) = card.home else { return };
        card.id = self.fresh_id();
        card.owner = None;
        card.up = false;
        card.rot = 0;
        self.piles[home].cards.insert(0, card);
    }

    /// Applies one player action. Invalid or forbidden actions do nothing.
    pub fn apply(&mut self, seat: usize, op: Op) {
        let who = self.players[seat].name.clone();
        let note = match op {
            Op::Move { id, x, y } => {
                if let Some(i) = self.find(seat, id).filter(|_| x.is_finite() && y.is_finite()) {
                    let mut item = self.items.remove(i);
                    item.x = x.clamp(0.0, WIDTH - item.w);
                    item.y = y.clamp(0.0, HEIGHT - item.h);
                    self.items.push(item);
                }
                None
            }
            Op::Flip { id } => self.find(seat, id).filter(|&i| self.items[i].kind == "card").map(|i| {
                self.items[i].up = !self.items[i].up;
                format!("{who} flipped a card")
            }),
            Op::Rotate { id } => {
                if let Some(i) = self.find(seat, id) {
                    // Roads need to follow hex edges.
                    let step = if self.items[i].kind == "road" { 30 } else { 90 };
                    self.items[i].rot = (self.items[i].rot + step) % 360;
                }
                None
            }
            Op::Roll { id } => self.find(seat, id).filter(|&i| self.items[i].kind == "die").map(|i| {
                let n: u8 = rand::random_range(1..=6);
                self.items[i].label = n.to_string();
                format!("{who} rolled {n}")
            }),
            Op::Take { id } => self.find(seat, id).filter(|&i| self.items[i].kind == "card").map(|i| {
                let mut card = self.items.remove(i);
                card.id = self.fresh_id();
                card.owner = Some(seat);
                card.up = true;
                self.items.push(card);
                format!("{who} took a card into their hand")
            }),
            Op::Play { id, x, y, up } => self
                .find(seat, id)
                .filter(|&i| self.items[i].owner == Some(seat) && x.is_finite() && y.is_finite())
                .map(|i| {
                    let mut card = self.items.remove(i);
                    card.id = self.fresh_id();
                    card.owner = None;
                    card.up = up;
                    card.x = x.clamp(0.0, WIDTH - card.w);
                    card.y = y.clamp(0.0, HEIGHT - card.h);
                    self.items.push(card);
                    format!("{who} played a card")
                }),
            Op::Give { id, to } => self
                .find(seat, id)
                .filter(|&i| self.items[i].owner == Some(seat) && to < self.players.len())
                .map(|i| {
                    self.items[i].id = self.fresh_id();
                    self.items[i].owner = Some(to);
                    format!("{who} gave a card to {}", self.players[to].name)
                }),
            Op::Return { id } => self.find(seat, id).filter(|&i| self.items[i].home.is_some()).map(|i| {
                self.put_back(i);
                format!("{who} put a card under its pile")
            }),
            Op::Draw { pile } => self
                .draw(pile, Some(seat))
                .then(|| format!("{who} drew from {}", self.piles[pile].name)),
            Op::Reveal { pile } => self
                .draw(pile, None)
                .then(|| format!("{who} turned over the top of {}", self.piles[pile].name)),
            Op::Deal { pile, n } => (pile < self.piles.len() && (1..=20).contains(&n)).then(|| {
                for _ in 0..n {
                    for p in 0..self.players.len() {
                        if self.players[p].online > 0 {
                            self.draw(pile, Some(p));
                        }
                    }
                }
                format!("{who} dealt {n} from {}", self.piles[pile].name)
            }),
            Op::Shuffle { pile } => (pile < self.piles.len()).then(|| {
                self.shuffle(pile);
                format!("{who} shuffled {}", self.piles[pile].name)
            }),
            // Every face-up card of this pile on the table goes back, then the pile is shuffled.
            Op::Collect { pile } => (pile < self.piles.len()).then(|| {
                while let Some(i) = self
                    .items
                    .iter()
                    .position(|c| c.home == Some(pile) && c.owner.is_none() && c.up && !c.locked)
                {
                    self.put_back(i);
                }
                self.shuffle(pile);
                format!("{who} collected and shuffled {}", self.piles[pile].name)
            }),
            Op::Score { player, delta } => self.players.get_mut(player).map(|p| {
                p.score = p.score.saturating_add(delta);
                format!("{who}: {} {delta:+} {}", p.name, self.score_name)
            }),
            Op::Load { game } => games::load(self, &game).then(|| format!("{who} set up a new game")),
        };
        if let Some(note) = note {
            self.log.push(note);
            if self.log.len() > 30 {
                self.log.remove(0);
            }
        }
    }

    /// Everything one player is allowed to see.
    pub fn view(&self, seat: usize) -> Value {
        let items: Vec<Item> = self
            .items
            .iter()
            .filter(|i| i.owner.is_none_or(|o| o == seat))
            .map(|i| {
                let mut i = i.clone();
                if i.kind == "card" && !i.up {
                    i.label.clear();
                    i.color = i.home.map_or("#345", |h| self.piles[h].back).into();
                }
                i
            })
            .collect();
        let players: Vec<Value> = self
            .players
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let hand = self.items.iter().filter(|i| i.owner == Some(n)).count();
                json!({"name": p.name, "score": p.score, "online": p.online > 0, "hand": hand})
            })
            .collect();
        let piles: Vec<Value> = self
            .piles
            .iter()
            .map(|p| json!({"name": p.name, "back": p.back, "x": p.x, "y": p.y, "count": p.cards.len()}))
            .collect();
        json!({
            "you": seat, "game": self.game, "score_name": self.score_name,
            "items": items, "players": players, "piles": piles, "log": self.log,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_players() -> Table {
        let mut t = Table::new();
        t.join("aaaaaaaaaaaaaaaa", "Ann").unwrap();
        t.join("bbbbbbbbbbbbbbbb", "Bob").unwrap();
        t
    }

    #[test]
    fn other_hands_and_piles_are_hidden() {
        let mut t = two_players();
        t.apply(0, Op::Draw { pile: 0 });
        let id = t.items.last().unwrap().id;
        assert_eq!(t.view(0)["items"].as_array().unwrap().len(), 1);
        assert_eq!(t.view(1)["items"].as_array().unwrap().len(), 0);
        assert_eq!(t.view(1)["players"][0]["hand"], 1);
        assert_eq!(t.view(1)["piles"][0]["count"], 51);
        assert!(t.view(1)["piles"][0].get("cards").is_none());

        // Bob cannot touch Ann's card.
        t.apply(1, Op::Take { id });
        t.apply(1, Op::Play { id, x: 0.0, y: 0.0, up: true });
        assert_eq!(t.items[0].owner, Some(0));

        // Played face down: new id, no face for anyone.
        t.apply(0, Op::Play { id, x: 10.0, y: 10.0, up: false });
        let seen = &t.view(1)["items"][0];
        assert_ne!(seen["id"], id);
        assert_eq!(seen["label"], "");
    }

    #[test]
    fn collect_shuffles_with_new_ids_and_loses_no_card() {
        let mut t = two_players();
        let before: Vec<u32> = t.piles[0].cards.iter().map(|c| c.id).collect();
        t.apply(0, Op::Reveal { pile: 0 });
        t.apply(0, Op::Deal { pile: 0, n: 5 });
        t.apply(0, Op::Collect { pile: 0 });
        assert_eq!(t.piles[0].cards.len(), 42);
        assert!(t.piles[0].cards.iter().all(|c| !before.contains(&c.id)));
    }

    #[test]
    fn bad_input_is_ignored() {
        let mut t = two_players();
        t.apply(0, Op::Draw { pile: 99 });
        t.apply(0, Op::Deal { pile: 0, n: 1_000_000 });
        t.apply(0, Op::Load { game: "nope".into() });
        t.apply(0, Op::Score { player: 99, delta: 1 });
        assert_eq!(t.piles[0].cards.len(), 52);
        assert!(t.join("short", "x").is_none());
    }

    #[test]
    fn every_game_has_its_pieces() {
        let mut t = two_players();
        let cards = |t: &Table| t.piles.iter().map(|p| p.cards.len()).sum::<usize>();
        let count = |t: &Table, k: &str| t.items.iter().filter(|i| i.kind == k).count();

        assert_eq!(cards(&t), 52);
        t.apply(0, Op::Load { game: "colours".into() });
        assert_eq!(cards(&t), 108);
        t.apply(0, Op::Load { game: "hexes".into() });
        assert_eq!(cards(&t), 5 * 19 + 25);
        assert_eq!(count(&t, "hex"), 19);
        assert_eq!(count(&t, "number"), 18 + 9); // tile numbers and harbours
        t.apply(0, Op::Load { game: "streets".into() });
        assert_eq!(cards(&t), 32);
        assert_eq!(count(&t, "space"), 40);
        assert_eq!(count(&t, "card"), 28);
        assert_eq!(t.players[0].score, 1500);
        assert!(t.items.iter().all(|i| i.x >= 0.0 && i.y >= 0.0 && i.x + i.w <= WIDTH && i.y + i.h <= HEIGHT));
    }
}
