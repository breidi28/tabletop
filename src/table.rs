//! The shared table. It moves pieces around and hides what players must not see; it knows no game rules.

use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::games;

pub const WIDTH: f64 = 1600.0;
pub const HEIGHT: f64 = 1000.0;
const MAX_PLAYERS: usize = 8;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u32,
    pub kind: String,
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
    /// Index of the pile a card came from. A card with none is a title card.
    pub home: Option<usize>,
    /// A square of the property board that takes houses and hotels.
    pub street: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Pile {
    pub name: String,
    pub back: String,
    pub x: f64,
    pub y: f64,
    pub cards: Vec<Item>,
}

#[derive(Serialize, Deserialize)]
pub struct Player {
    /// Empty once the player has moved to another seat, which makes this one free.
    token: String,
    pub name: String,
    /// Points, or money in the street game.
    pub score: i64,
    #[serde(skip)]
    pub online: u32,
    /// Orders the away seats: the lowest has been empty longest.
    #[serde(skip)]
    left: u32,
}

/// What Undo can bring back. Seats and names are never rolled back.
#[derive(PartialEq)]
struct Snapshot {
    game: String,
    score_name: String,
    start_score: i64,
    items: Vec<Item>,
    piles: Vec<Pile>,
    rolls: u32,
    scores: Vec<i64>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Table {
    pub game: String,
    pub score_name: String,
    pub start_score: i64,
    pub items: Vec<Item>,
    pub piles: Vec<Pile>,
    pub players: Vec<Player>,
    log: Vec<String>,
    next_id: u32,
    /// Counts dice throws, so clients can animate one that repeats a number.
    pub rolls: u32,
    #[serde(skip)]
    history: Vec<Snapshot>,
    #[serde(skip)]
    departures: u32,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Move { id: u32, x: f64, y: f64 },
    Flip { id: u32 },
    Rotate { id: u32 },
    Roll,
    Take { id: u32 },
    /// Without a position the card goes to the game's clear spot.
    Play { id: u32, x: Option<f64>, y: Option<f64>, up: bool },
    Give { id: u32, to: usize },
    Return { id: u32 },
    Draw { pile: usize },
    Place { pile: usize, x: f64, y: f64 },
    Reveal { pile: usize },
    Deal { pile: usize, n: usize },
    Shuffle { pile: usize },
    Collect { pile: usize },
    Score { player: usize, delta: i64 },
    /// Money in the street game. `None` is the bank.
    Pay { from: Option<usize>, to: Option<usize>, amount: i64 },
    Undo,
    Load { game: String },
}

impl Table {
    pub fn new() -> Self {
        let mut t = Table::default();
        games::load(&mut t, "cards");
        t
    }

    /// Returns the seat for this token, finding one for a new player.
    pub fn join(&mut self, token: &str, name: &str) -> Option<usize> {
        if token.len() < 16 || token.len() > 64 {
            return None;
        }
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(20).collect();
        let mine = self.players.iter().position(|p| p.token == token);
        // A friend on a new link has a new token: their name wins back the seat they left.
        // Only someone who holds nothing yet can do that.
        let left_behind = self
            .players
            .iter()
            .position(|p| !name.is_empty() && p.name == name && p.online == 0 && !p.token.is_empty() && p.token != token)
            .filter(|_| mine.is_none_or(|m| self.is_blank(m)));
        let seat = if let Some(seat) = left_behind {
            if let Some(m) = mine {
                self.players[m].token.clear();
                self.players[m].name = format!("Player {}", m + 1);
            }
            self.players[seat].token = token.into();
            self.note(format!("{name} is back"));
            seat
        } else if let Some(seat) = mine {
            seat
        } else {
            self.new_seat(token)?
        };
        if !name.is_empty() {
            self.players[seat].name = name;
        }
        self.players[seat].online += 1;
        Some(seat)
    }

    fn is_blank(&self, seat: usize) -> bool {
        self.players[seat].score == self.start_score && !self.items.iter().any(|i| i.owner == Some(seat))
    }

    /// A free seat, a new one, or else the one that has been empty longest.
    fn new_seat(&mut self, token: &str) -> Option<usize> {
        let player = |n: usize, score| Player { token: token.into(), name: format!("Player {}", n + 1), score, online: 0, left: 0 };
        if let Some(n) = self.players.iter().position(|p| p.token.is_empty() && p.online == 0) {
            self.players[n] = player(n, self.start_score);
            return Some(n);
        }
        if self.players.len() < MAX_PLAYERS {
            self.players.push(player(self.players.len(), self.start_score));
            return Some(self.players.len() - 1);
        }
        let n = (0..self.players.len()).filter(|&n| self.players[n].online == 0).min_by_key(|&n| (!self.is_blank(n), self.players[n].left))?;
        // The newcomer must not see the old hand: it goes back where it came from.
        while let Some(i) = self.items.iter().position(|c| c.owner == Some(n)) {
            if self.items[i].home.is_some() {
                self.put_back(i);
            } else {
                self.items[i].owner = None;
            }
        }
        for pile in 0..self.piles.len() {
            self.shuffle(pile);
        }
        // Undo would hand the old cards back.
        self.history.clear();
        self.note(format!("A new player took {}'s empty seat", self.players[n].name));
        self.players[n] = player(n, self.start_score);
        Some(n)
    }

    pub fn leave(&mut self, seat: usize) {
        self.players[seat].online -= 1;
        self.departures += 1;
        self.players[seat].left = self.departures;
    }

    fn note(&mut self, line: String) {
        self.log.push(line);
        if self.log.len() > 30 {
            self.log.remove(0);
        }
    }

    /// The table as text for the save file. It holds tokens and hidden cards.
    pub fn save(&self) -> String {
        serde_json::to_string(self).expect("the table is plain data")
    }

    /// Reads a save file back. Returns `None` if it is damaged.
    pub fn restore(saved: &str) -> Option<Self> {
        let t: Table = serde_json::from_str(saved).ok()?;
        let cards = t.items.iter().chain(t.piles.iter().flat_map(|p| &p.cards));
        let sound = cards.into_iter().all(|c| {
            c.home.is_none_or(|h| h < t.piles.len()) && c.owner.is_none_or(|o| o < t.players.len())
        });
        (sound && ["cards", "colours", "hexes", "streets"].contains(&t.game.as_str())).then_some(t)
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            game: self.game.clone(),
            score_name: self.score_name.clone(),
            start_score: self.start_score,
            items: self.items.clone(),
            piles: self.piles.clone(),
            rolls: self.rolls,
            scores: self.players.iter().map(|p| p.score).collect(),
        }
    }

    fn undo(&mut self) -> bool {
        let Some(old) = self.history.pop() else { return false };
        (self.game, self.score_name, self.start_score) = (old.game, old.score_name, old.start_score);
        // A throw cannot be taken back: dice still on the table keep their faces.
        let thrown: Vec<(u32, String)> = self.items.iter().filter(|i| i.kind == "die").map(|i| (i.id, i.label.clone())).collect();
        let rolls = self.rolls;
        (self.items, self.piles, self.rolls) = (old.items, old.piles, old.rolls);
        for die in &mut self.items {
            if let Some((_, face)) = thrown.iter().find(|(id, _)| *id == die.id) {
                die.label = face.clone();
                self.rolls = rolls;
            }
        }
        for (n, p) in self.players.iter_mut().enumerate() {
            p.score = old.scores.get(n).copied().unwrap_or(self.start_score);
        }
        true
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
    fn snap_to_square(&self, item: &mut Item) -> bool {
        let house = item.label == "House";
        let token = item.kind == "token";
        if !(token || house || item.label == "Hotel") {
            return true;
        }
        let (x, y) = (item.x + item.w / 2.0, item.y + item.h / 2.0);
        let Some(square) = self.items.iter().find(|s| {
            // Squares on the sides are turned, so their width and height swap.
            let (w, h) = if s.rot % 180 == 90 { (s.h, s.w) } else { (s.w, s.h) };
            s.kind == "space" && (x - s.x - s.w / 2.0).abs() <= w / 2.0 && (y - s.y - s.h / 2.0).abs() <= h / 2.0
        }) else {
            return true;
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
            at(if seat % 2 == 0 { -18.0 } else { 18.0 }, 24.0 - (seat / 2) as f64 * 22.0)
        } else {
            if !square.street {
                return true;
            }
            let taken = |p: (f64, f64)| {
                self.items.iter().any(|o| o.label == item.label && (o.x + o.w / 2.0 - p.0).hypot(o.y + o.h / 2.0 - p.1) < 5.0)
            };
            let from = |p: (f64, f64)| (p.0 - x).hypot(p.1 - y);
            // Four houses fit on a street, and one hotel.
            let slots: &[f64] = if house { &[-27.0, -9.0, 9.0, 27.0] } else { &[0.0] };
            let free = slots.iter().map(|&along| at(along, 52.0)).filter(|&p| !taken(p));
            let Some(free) = free.min_by(|a, b| from(*a).total_cmp(&from(*b))) else {
                return false;
            };
            free
        };
        (item.x, item.y) = (spot.0 - item.w / 2.0, spot.1 - item.h / 2.0);
        true
    }

    /// Whether this spot on the hex board already holds a piece that `item` cannot share it with.
    fn is_taken(&self, item: &Item, (x, y): (f64, f64)) -> bool {
        let road = item.label == "Road";
        self.items.iter().any(|o| {
            let same_sort = if road { o.label == "Road" } else { matches!(o.label.as_str(), "Settlement" | "City") };
            // A city may cover its owner's settlement.
            let upgrade = item.label == "City" && o.label == "Settlement" && o.color == item.color;
            same_sort && !upgrade && (o.x + o.w / 2.0 - x).hypot(o.y + o.h / 2.0 - y) < 5.0
        })
    }

    /// Moves a piece onto the board spot it belongs to. False means every spot in reach is taken.
    /// On the hex board roads belong on tile edges and buildings on tile corners.
    fn snap(&self, item: &mut Item) -> bool {
        if self.game == "streets" {
            return self.snap_to_square(item);
        }
        let road = match (self.game.as_str(), item.label.as_str()) {
            ("hexes", "Road") => true,
            ("hexes", "Settlement" | "City") => false,
            _ => return true,
        };
        let centre = (item.x + item.w / 2.0, item.y + item.h / 2.0);
        // (distance, point, angle) of the closest spot within reach.
        let mut best: Option<(f64, (f64, f64), u16)> = None;
        let mut full = false;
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
                if far <= 40.0 && self.is_taken(item, point) {
                    full = true;
                } else if far <= 40.0 && best.is_none_or(|b| far < b.0) {
                    best = Some((far, point, angle));
                }
            }
        }
        if best.is_none() && full {
            return false;
        }
        // Off the board a road lies flat again, ready for the supply.
        item.rot = best.map_or(0, |b| b.2);
        if let Some((_, (x, y), _)) = best {
            (item.x, item.y) = (x - item.w / 2.0, y - item.h / 2.0);
        }
        true
    }

    /// Where a card played by button or turned over lands, clear of the board and decks.
    fn spot(&self) -> (f64, f64) {
        let (x, y) = match self.game.as_str() {
            "hexes" => (25.0, 430.0),
            "streets" => (520.0, 250.0),
            _ => (880.0, 390.0),
        };
        (x + rand::random_range(0.0..16.0), y + rand::random_range(0.0..40.0))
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
        // A throw cannot be taken back.
        let before = (!matches!(op, Op::Undo | Op::Roll)).then(|| self.snapshot());
        if let Some(note) = self.act(seat, op) {
            self.note(note);
        }
        if let Some(before) = before.filter(|b| *b != self.snapshot()) {
            self.history.push(before);
            if self.history.len() > 30 {
                self.history.remove(0);
            }
        }
    }

    fn act(&mut self, seat: usize, op: Op) -> Option<String> {
        let who = self.players[seat].name.clone();
        match op {
            Op::Move { id, x, y } => {
                if let Some(i) = self.find(seat, id).filter(|_| x.is_finite() && y.is_finite()) {
                    let original = self.items.remove(i);
                    let mut item = original.clone();
                    item.x = x.clamp(0.0, WIDTH - item.w);
                    item.y = y.clamp(0.0, HEIGHT - item.h);
                    if self.snap(&mut item) {
                        self.items.push(item);
                    } else {
                        self.items.insert(i, original);
                    }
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
                // Title cards are public, so the log names them.
                let what = match card.home {
                    None => card.label.lines().next().unwrap_or_default().to_string(),
                    Some(_) => "a card".into(),
                };
                self.items.push(card);
                format!("{who} took {what} into their hand")
            }),
            Op::Play { id, x, y, up } => self
                .find(seat, id)
                .filter(|&i| self.items[i].owner == Some(seat) && x.is_none_or(f64::is_finite) && y.is_none_or(f64::is_finite))
                .map(|i| {
                    let (sx, sy) = self.spot();
                    let mut card = self.items.remove(i);
                    card.id = self.fresh_id();
                    card.owner = None;
                    card.up = up;
                    card.x = x.unwrap_or(sx).clamp(0.0, WIDTH - card.w);
                    card.y = y.unwrap_or(sy).clamp(0.0, HEIGHT - card.h);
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
                let name = self.piles[pile].name.clone();
                if let Some(card) = self.items.last_mut() {
                    card.up = card.label == name || self.game == "streets";
                    card.x = x.clamp(0.0, WIDTH - card.w);
                    card.y = y.clamp(0.0, HEIGHT - card.h);
                }
                format!("{who} took a card from {name}")
            }),
            Op::Reveal { pile } => self.draw(pile, None).then(|| {
                let spot = self.spot();
                if let Some(card) = self.items.last_mut() {
                    (card.x, card.y) = spot;
                }
                format!("{who} turned over the top of {}", self.piles[pile].name)
            }),
            Op::Deal { pile, n } => {
                let seats: Vec<usize> = (0..self.players.len()).filter(|&p| self.players[p].online > 0).collect();
                let left = self.piles.get(pile)?.cards.len();
                if !(1..=20).contains(&n) || seats.is_empty() {
                    return None;
                }
                // Only whole rounds, so everyone gets the same number.
                let rounds = n.min(left / seats.len());
                for _ in 0..rounds {
                    for &p in &seats {
                        self.draw(pile, Some(p));
                    }
                }
                let short = if rounds < n { ", all that would go round" } else { "" };
                (rounds > 0).then(|| format!("{who} dealt {rounds} from {}{short}", self.piles[pile].name))
            }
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
            // Money only moves by paying, so nobody can edit another player's.
            Op::Score { player, delta } => self.players.get_mut(player).filter(|_| self.game != "streets").map(|p| {
                p.score = p.score.saturating_add(delta);
                format!("{who}: {} {delta:+} {}", p.name, self.score_name)
            }),
            Op::Pay { from, to, amount } => self.pay(seat, from, to, amount),
            Op::Undo => self.undo().then(|| format!("{who} undid the last move")),
            Op::Load { game } => games::load(self, &game).then(|| format!("{who} set up a new game")),
        }
    }

    fn pay(&mut self, seat: usize, from: Option<usize>, to: Option<usize>, amount: i64) -> Option<String> {
        // You pay from your own money, or collect from the bank.
        let allowed = self.game == "streets"
            && amount > 0
            && amount <= 1_000_000
            && from != to
            && from.is_none_or(|f| f == seat && self.players[f].score >= amount)
            && to.is_none_or(|t| self.players.get(t).is_some_and(|p| !p.token.is_empty()));
        if !allowed {
            return None;
        }
        if let Some(f) = from {
            self.players[f].score -= amount;
        }
        if let Some(t) = to {
            self.players[t].score = self.players[t].score.saturating_add(amount);
        }
        let name = |n: Option<usize>| n.map_or("the bank".into(), |n| self.players[n].name.clone());
        Some(match from {
            Some(_) => format!("{} paid {amount} to {}", name(from), name(to)),
            None => format!("The bank paid {amount} to {}", name(to)),
        })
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
                    i.color = i.home.map_or("#345", |h| self.piles[h].back.as_str()).into();
                }
                i
            })
            .collect();
        let players: Vec<Value> = self
            .players
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let held = || self.items.iter().filter(move |i| i.owner == Some(n));
                // Who owns which property is no secret.
                let titles: Vec<Value> = held()
                    .filter(|i| i.home.is_none())
                    .map(|i| json!({"name": i.label.lines().next(), "color": i.color}))
                    .collect();
                json!({"name": p.name, "score": p.score, "online": p.online > 0, "hand": held().count(),
                    "titles": titles, "free": p.token.is_empty()})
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
            "undo": !self.history.is_empty(),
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
        t.apply(1, Op::Play { id, x: None, y: None, up: true });
        assert_eq!(t.items[0].owner, Some(0));

        // Played face down: new id, no face for anyone.
        t.apply(0, Op::Play { id, x: Some(10.0), y: Some(10.0), up: false });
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
        for (n, name) in ["Car", "Hat", "Boat", "Bell", "Key", "Mug", "Crown", "Rocket"].iter().enumerate() {
            let got = drop(&mut t, name, 0, centre(&squares[0]));
            let (cx, cy) = centre(&squares[0]);
            assert!((got.0 - cx).abs() <= 44.0 && (got.1 - cy).abs() <= 44.0, "token {n}: {got:?}");
        }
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

    const A: &str = "aaaaaaaaaaaaaaaa";

    #[test]
    fn a_name_wins_back_a_seat_and_a_full_table_reuses_the_longest_away() {
        let mut t = two_players();
        t.apply(0, Op::Draw { pile: 0 });
        t.leave(0);
        // Ann comes back on a new link: first nameless, then with her name typed.
        let token = "new-link-token-of-ann";
        let spare = t.join(token, "").unwrap();
        t.leave(spare);
        assert_eq!(t.join(token, "Ann"), Some(0));
        assert_eq!(t.view(0)["players"][0]["hand"], 1);
        assert_eq!(t.view(0)["players"][spare]["free"], true);
        assert!(t.join(A, "").is_some(), "the old token is a stranger now");

        // Fill the table, empty it, and a ninth person still gets in without seeing old cards.
        let mut t = Table::new();
        for n in 0..8 {
            let seat = t.join(&format!("player-token-number-{n}"), "").unwrap();
            t.apply(seat, Op::Draw { pile: 0 });
        }
        assert!(t.join("one-too-many-token", "").is_none());
        t.leave(3);
        t.leave(1);
        assert_eq!(t.join("one-too-many-token", ""), Some(3));
        assert_eq!(t.view(3)["players"][3]["hand"], 0);
        assert_eq!(t.piles[0].cards.len(), 52 - 7);
        assert_eq!(t.view(3)["undo"], false);
    }

    #[test]
    fn undo_and_save_keep_the_table() {
        let mut t = two_players();
        t.apply(0, Op::Draw { pile: 0 });
        t.apply(0, Op::Load { game: "streets".into() });
        t.leave(1);
        t.apply(0, Op::Undo);
        assert_eq!((t.game.as_str(), t.view(0)["players"][0]["hand"].as_u64()), ("cards", Some(1)));
        assert_eq!(t.players[1].online, 0, "undo never touches who is here");

        let saved = t.save();
        let mut back = Table::restore(&saved).expect("a saved table loads");
        assert_eq!(back.view(0)["piles"][0]["count"], 51);
        assert_eq!(back.join(A, ""), Some(0));
        assert_eq!(back.view(0)["players"][0]["hand"], 1);
        assert!(Table::restore("{\"game\":").is_none());
    }

    #[test]
    fn money_only_moves_by_paying() {
        let mut t = two_players();
        t.apply(0, Op::Load { game: "streets".into() });
        t.apply(0, Op::Pay { from: Some(0), to: Some(1), amount: 135 });
        t.apply(0, Op::Pay { from: None, to: Some(0), amount: 200 });
        assert_eq!((t.players[0].score, t.players[1].score), (1565, 1635));
        for (from, to, amount) in [(Some(1), Some(0), 5), (Some(0), Some(1), 9999), (Some(0), Some(1), -5), (None, None, 5), (Some(0), Some(7), 5)] {
            t.apply(0, Op::Pay { from, to, amount });
        }
        t.apply(0, Op::Score { player: 1, delta: -500 });
        assert_eq!((t.players[0].score, t.players[1].score), (1565, 1635));

        // Undo takes back the payment, never the throw.
        t.apply(0, Op::Pay { from: Some(0), to: None, amount: 10 });
        t.apply(0, Op::Roll);
        let dice = |t: &Table| t.items.iter().filter(|i| i.kind == "die").map(|i| i.label.clone()).collect::<Vec<_>>();
        let thrown = dice(&t);
        t.apply(0, Op::Undo);
        assert_eq!((t.players[0].score, t.rolls, dice(&t)), (1565, 1, thrown));

        let deed = t.items.iter().find(|i| i.kind == "card" && i.label.starts_with("Mill Lane\n")).unwrap().id;
        t.apply(1, Op::Take { id: deed });
        assert_eq!(t.view(0)["players"][1]["titles"][0]["name"], "Mill Lane");
    }

    #[test]
    fn taken_spots_send_a_piece_back() {
        let mut t = two_players();
        t.apply(0, Op::Load { game: "hexes".into() });
        let hex = t.items.iter().find(|i| i.kind == "hex").unwrap().clone();
        let top = (hex.x + hex.w / 2.0, hex.y);
        let drop = |t: &mut Table, label: &str, nth: usize| {
            let p = t.items.iter().filter(|i| i.label == label).nth(nth).unwrap().clone();
            t.apply(0, Op::Move { id: p.id, x: top.0 - p.w / 2.0, y: top.1 - p.h / 2.0 });
            let after = t.items.iter().find(|i| i.id == p.id).unwrap();
            (after.x, after.y) != (p.x, p.y)
        };
        // Pieces come red first (5 settlements, 4 cities), then blue.
        assert!(drop(&mut t, "Settlement", 0));
        assert!(!drop(&mut t, "Settlement", 6), "the corner is taken");
        assert!(!drop(&mut t, "City", 5), "another colour cannot build over it");
        assert!(drop(&mut t, "City", 0), "its owner can");

        t.apply(0, Op::Load { game: "streets".into() });
        let street = t.items.iter().filter(|i| i.kind == "space").nth(1).unwrap().clone();
        for n in 0..5 {
            let p = t.items.iter().filter(|i| i.label == "House").nth(n).unwrap().clone();
            t.apply(0, Op::Move { id: p.id, x: street.x + 20.0, y: street.y + 50.0 });
            let after = t.items.iter().find(|i| i.id == p.id).unwrap();
            assert_eq!((after.x, after.y) != (p.x, p.y), n < 4, "house {n}");
        }
    }

    #[test]
    fn a_short_deck_deals_whole_rounds_only() {
        let mut t = two_players();
        t.join("cccccccccccccccc", "Cat").unwrap();
        t.apply(0, Op::Deal { pile: 0, n: 20 });
        assert_eq!(t.view(0)["players"][2]["hand"], 17);
        assert_eq!(t.piles[0].cards.len(), 1);
        assert_eq!(t.view(0)["log"].as_array().unwrap().last().unwrap(), "Ann dealt 17 from Deck, all that would go round");
    }

    #[test]
    fn the_page_has_a_menu_entry_for_every_game() {
        let page = include_str!("../static/index.html");
        for game in ["cards", "colours", "hexes", "streets"] {
            assert!(page.contains(&format!("\n  {game}: [")), "{game}");
            assert!(games::load(&mut Table::new(), game));
        }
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
