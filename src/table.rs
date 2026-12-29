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
    /// Counts dice throws, so clients can animate one that repeats a number.
    pub rolls: u32,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Move { id: u32, x: f64, y: f64 },
    Flip { id: u32 },
    Rotate { id: u32 },
    Roll,
    Take { id: u32 },
    Play { id: u32, x: f64, y: f64, up: bool },
    Give { id: u32, to: usize },
    Return { id: u32 },
    Draw { pile: usize },
    Place { pile: usize, x: f64, y: f64 },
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

    /// Tokens belong on a square, houses and hotels on a street's colour band.
    fn snap_to_square(&self, item: &mut Item) {
        let house = item.label == "House";
        let token = item.kind == "token";
        if !(token || house || item.label == "Hotel") {
            return;
        }
        let (x, y) = (item.x + item.w / 2.0, item.y + item.h / 2.0);
        let Some(square) = self.items.iter().find(|s| {
            // Squares on the sides are turned, so their width and height swap.
            let (w, h) = if s.rot % 180 == 90 { (s.h, s.w) } else { (s.w, s.h) };
            s.kind == "space" && (x - s.x - s.w / 2.0).abs() <= w / 2.0 && (y - s.y - s.h / 2.0).abs() <= h / 2.0
        }) else {
            return;
        };
        let (cx, cy) = (square.x + square.w / 2.0, square.y + square.h / 2.0);
        // Unit step from this square towards the middle of the board.
        let (bx, by) = games::BOARD_MIDDLE;
        let (ix, iy) = if (cy - by).abs() > (cx - bx).abs() { (0.0, (by - cy).signum()) } else { ((bx - cx).signum(), 0.0) };
        // A point `along` the square's edge and `inward` from its centre.
        let at = |along: f64, inward: f64| (cx + ix * inward - iy * along, cy + iy * inward + ix * along);
        let spot = if token {
            // Every colour has its own place, so tokens sharing a square do not hide each other.
            let seat = games::PLAYER_COLOURS.iter().position(|c| *c == item.color).unwrap_or(0);
            at(if seat % 2 == 0 { -18.0 } else { 18.0 }, 16.0 - (seat / 2) as f64 * 24.0)
        } else {
            let street = square.label.contains('\n') && !["#999", "#578"].contains(&square.color.as_str());
            if !street {
                return;
            }
            if house {
                let taken = |p: (f64, f64)| {
                    self.items.iter().any(|o| o.label == "House" && (o.x + o.w / 2.0 - p.0).hypot(o.y + o.h / 2.0 - p.1) < 5.0)
                };
                let from = |p: (f64, f64)| (p.0 - x).hypot(p.1 - y);
                let slots = [-27.0, -9.0, 9.0, 27.0].map(|along| at(along, 52.0));
                let Some(free) = slots.into_iter().filter(|&p| !taken(p)).min_by(|a, b| from(*a).total_cmp(&from(*b))) else {
                    return;
                };
                free
            } else {
                at(0.0, 52.0)
            }
        };
        (item.x, item.y) = (spot.0 - item.w / 2.0, spot.1 - item.h / 2.0);
    }

    /// On the hex board roads belong on tile edges and buildings on tile corners.
    fn snap(&self, item: &mut Item) {
        if self.game == "streets" {
            return self.snap_to_square(item);
        }
        let road = match (self.game, item.label.as_str()) {
            ("hexes", "Road") => true,
            ("hexes", "Settlement" | "City") => false,
            _ => return,
        };
        let centre = (item.x + item.w / 2.0, item.y + item.h / 2.0);
        // (distance, point, angle) of the closest spot within reach.
        let mut best: Option<(f64, (f64, f64), u16)> = None;
        for hex in self.items.iter().filter(|i| i.kind == "hex") {
            let (cx, cy, dx, dy) = (hex.x + hex.w / 2.0, hex.y + hex.h / 2.0, hex.w / 2.0, hex.h / 4.0);
            let corners = [(cx, cy - 2.0 * dy), (cx + dx, cy - dy), (cx + dx, cy + dy), (cx, cy + 2.0 * dy), (cx - dx, cy + dy), (cx - dx, cy - dy)];
            for k in 0..6 {
                let (a, b) = (corners[k], corners[(k + 1) % 6]);
                let (point, angle) = if road {
                    let steps = ((b.1 - a.1).atan2(b.0 - a.0).to_degrees() / 30.0).round() as i32;
                    (((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), (steps * 30).rem_euclid(180) as u16)
                } else {
                    (a, 0)
                };
                let far = (point.0 - centre.0).hypot(point.1 - centre.1);
                if far <= 40.0 && best.is_none_or(|b| far < b.0) {
                    best = Some((far, point, angle));
                }
            }
        }
        // Off the board a road lies flat again, ready for the supply.
        item.rot = best.map_or(0, |b| b.2);
        if let Some((_, (x, y), _)) = best {
            (item.x, item.y) = (x - item.w / 2.0, y - item.h / 2.0);
        }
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
                    self.snap(&mut item);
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
            // All dice are thrown together.
            Op::Roll => {
                let thrown: Vec<u8> = self
                    .items
                    .iter_mut()
                    .filter(|i| i.kind == "die")
                    .map(|die| {
                        let n = rand::random_range(1..=6);
                        die.label = n.to_string();
                        n
                    })
                    .collect();
                (!thrown.is_empty()).then(|| {
                    self.rolls += 1;
                    let parts: Vec<String> = thrown.iter().map(u8::to_string).collect();
                    format!("{who} rolled {} = {}", parts.join(" + "), thrown.iter().sum::<u8>())
                })
            }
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
            // A card dragged out of a pile onto the table. Only resource cards, which match
            // their pile's name, land face up; anything else stays secret.
            Op::Place { pile, x, y } => (x.is_finite() && y.is_finite() && self.draw(pile, None)).then(|| {
                let name = self.piles[pile].name;
                if let Some(card) = self.items.last_mut() {
                    card.up = card.label == name || self.game == "streets";
                    card.x = x.clamp(0.0, WIDTH - card.w);
                    card.y = y.clamp(0.0, HEIGHT - card.h);
                }
                format!("{who} took a card from {name}")
            }),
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
            "items": items, "players": players, "piles": piles, "log": self.log, "rolls": self.rolls,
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
    fn roads_and_buildings_snap_to_the_board() {
        let mut t = two_players();
        t.apply(0, Op::Load { game: "hexes".into() });
        let hex = t.items.iter().find(|i| i.kind == "hex").unwrap().clone();
        let (cx, cy, dx, dy) = (hex.x + hex.w / 2.0, hex.y + hex.h / 2.0, hex.w / 2.0, hex.h / 4.0);
        // Drops a piece with its centre near (x, y) and returns where its centre ends up.
        let drop = |t: &mut Table, label: &str, x: f64, y: f64| {
            let p = t.items.iter().find(|i| i.label == label).unwrap().clone();
            t.apply(0, Op::Move { id: p.id, x: x - p.w / 2.0 + 9.0, y: y - p.h / 2.0 - 7.0 });
            let p = t.items.last().unwrap();
            (p.x + p.w / 2.0, p.y + p.h / 2.0, p.rot)
        };
        let near = |got: (f64, f64, u16), x: f64, y: f64| (got.0 - x).abs() < 1.0 && (got.1 - y).abs() < 1.0;
        for (x, y, angle) in [(cx + dx / 2.0, cy - 1.5 * dy, 30), (cx + dx, cy, 90), (cx + dx / 2.0, cy + 1.5 * dy, 150)] {
            let got = drop(&mut t, "Road", x, y);
            assert!(near(got, x, y) && got.2 == angle, "road at {angle}: {got:?}");
        }
        for label in ["Settlement", "City"] {
            assert!(near(drop(&mut t, label, cx, cy - 2.0 * dy), cx, cy - 2.0 * dy));
        }
        // In the supply area pieces stay where they are put.
        assert!(near(drop(&mut t, "Road", 1400.0, 500.0), 1409.0, 493.0));
    }

    #[test]
    fn dice_roll_together_and_pile_drops_keep_secrets() {
        let mut t = two_players();
        t.apply(0, Op::Load { game: "hexes".into() });
        t.apply(0, Op::Roll);
        assert_eq!(t.view(1)["rolls"], 1);
        t.apply(0, Op::Load { game: "hexes".into() });
        assert_eq!(t.view(1)["rolls"], 0);
        t.apply(0, Op::Roll);
        assert!(t.items.iter().filter(|i| i.kind == "die").all(|d| (1..=6).contains(&d.label.parse::<u8>().unwrap())));
        t.apply(0, Op::Place { pile: 0, x: 5.0, y: 5.0 });
        assert!(t.items.last().unwrap().up);
        t.apply(0, Op::Place { pile: 5, x: 5.0, y: 5.0 });
        assert_eq!(t.view(0)["items"].as_array().unwrap().last().unwrap()["label"], "");
        t.apply(0, Op::Place { pile: 99, x: 5.0, y: 5.0 });
    }

    #[test]
    fn tokens_and_houses_snap_to_squares() {
        let mut t = two_players();
        t.apply(0, Op::Load { game: "streets".into() });
        let squares: Vec<Item> = t.items.iter().filter(|i| i.kind == "space").cloned().collect();
        let centre = |i: &Item| (i.x + i.w / 2.0, i.y + i.h / 2.0);
        // Moves the first piece with this label (skipping `nth`) to a point and returns its centre.
        let drop = |t: &mut Table, label: &str, nth: usize, (x, y): (f64, f64)| {
            let p = t.items.iter().filter(|i| i.label == label).nth(nth).unwrap().clone();
            t.apply(0, Op::Move { id: p.id, x: x - p.w / 2.0, y: y - p.h / 2.0 });
            centre(t.items.last().unwrap())
        };
        // Square 1 is a street on the bottom row, square 11 one on the left side.
        let (bx, by) = centre(&squares[1]);
        let car = drop(&mut t, "Car", 0, (bx + 5.0, by + 5.0));
        let hat = drop(&mut t, "Hat", 0, (bx + 5.0, by + 5.0));
        assert!(car != hat && (car.0 - bx).abs() <= 38.0 && (car.1 - by).abs() <= 65.0);
        // Houses line up on the band, each in its own place.
        let first = drop(&mut t, "House", 0, (bx - 30.0, by));
        let second = drop(&mut t, "House", 0, (bx - 30.0, by));
        assert!((first.1 - (by - 52.0)).abs() < 1.0 && (second.1 - first.1).abs() < 1.0 && (first.0 - second.0).abs() > 10.0);
        let (lx, ly) = centre(&squares[11]);
        let hotel = drop(&mut t, "Hotel", 0, (lx, ly));
        assert!((hotel.0 - (lx + 52.0)).abs() < 1.0 && (hotel.1 - ly).abs() < 1.0);
        // Away from the squares nothing moves.
        assert_eq!(drop(&mut t, "Car", 0, (1300.0, 900.0)), (1300.0, 900.0));
        t.apply(0, Op::Place { pile: 0, x: 500.0, y: 500.0 });
        assert!(t.items.last().unwrap().up);
    }

    #[test]
    fn every_game_has_its_pieces() {
        let mut t = two_players();
        let cards = |t: &Table| t.piles.iter().map(|p| p.cards.len()).sum::<usize>();
        let count = |t: &Table, k: &str| t.items.iter().filter(|i| i.kind == k).count();
        let fits = |t: &Table| {
            let all = t.items.iter().chain(t.piles.iter().flat_map(|p| &p.cards));
            all.into_iter().all(|i| i.x >= 0.0 && i.y >= 0.0 && i.x + i.w <= WIDTH && i.y + i.h <= HEIGHT)
        };

        assert_eq!(cards(&t), 52);
        assert!(fits(&t));
        t.apply(0, Op::Load { game: "colours".into() });
        assert_eq!(cards(&t), 108);
        assert!(fits(&t));
        t.apply(0, Op::Load { game: "hexes".into() });
        assert_eq!(cards(&t), 5 * 19 + 25);
        assert_eq!(count(&t, "hex"), 19);
        assert!(fits(&t));
        assert_eq!(count(&t, "number"), 18);
        assert_eq!(count(&t, "port"), 9);
        t.apply(0, Op::Load { game: "streets".into() });
        assert_eq!(cards(&t), 32);
        assert_eq!(count(&t, "space"), 40);
        assert_eq!(count(&t, "card"), 28);
        assert_eq!(t.players[0].score, 1500);
        assert!(fits(&t));
    }
}
