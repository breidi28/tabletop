//! Starting layouts. All names and card text are our own.

use rand::seq::SliceRandom;

use crate::table::{Item, Pile, Table};

pub const PLAYER_COLOURS: [&str; 8] =
    ["#d33", "#27c", "#eee", "#e80", "#393", "#82a", "#222", "#e6b"];

fn item(t: &mut Table, kind: &str, (x, y, w, h): (f64, f64, f64, f64), label: &str, color: &str) -> Item {
    Item {
        id: t.fresh_id(),
        kind: kind.into(),
        x,
        y,
        w,
        h,
        up: true,
        label: label.into(),
        color: color.into(),
        ..Item::default()
    }
}

fn place(t: &mut Table, kind: &str, rect: (f64, f64, f64, f64), label: &str, color: &str) {
    let i = item(t, kind, rect, label, color);
    t.items.push(i);
}

/// Adds a face-down, shuffled pile of (label, colour) cards.
fn pile(t: &mut Table, name: &str, back: &str, x: f64, y: f64, cards: Vec<(String, &str)>) {
    let index = t.piles.len();
    let (w, h) = if matches!(t.game.as_str(), "cards" | "colours") { (150.0, 210.0) } else { (80.0, 112.0) };
    let cards = cards
        .into_iter()
        .map(|(label, color)| {
            let mut c = item(t, "card", (x, y, w, h), &label, color);
            c.up = false;
            c.home = Some(index);
            c
        })
        .collect();
    t.piles.push(Pile { name: name.into(), back: back.into(), x, y, cards });
    t.shuffle(index);
}

/// Replaces the table with a fresh game. Returns false for an unknown game.
pub fn load(t: &mut Table, game: &str) -> bool {
    let (game, score_name, start_score) = match game {
        "cards" => ("cards", "points", 0),
        "colours" => ("colours", "points", 0),
        "hexes" => ("hexes", "points", 0),
        "streets" => ("streets", "coins", 1500),
        _ => return false,
    };
    (t.game, t.score_name, t.start_score) = (game.into(), score_name.into(), start_score);
    t.items.clear();
    t.rolls = 0;
    t.piles.clear();
    for p in &mut t.players {
        p.score = start_score;
    }
    match game {
        "cards" => cards(t),
        "colours" => colours(t),
        "hexes" => hexes(t),
        _ => streets(t),
    }
    true
}

fn cards(t: &mut Table) {
    let mut deck = Vec::new();
    for (suit, color) in [("♠", "#222"), ("♥", "#b22"), ("♦", "#b22"), ("♣", "#222")] {
        for rank in ["A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K"] {
            deck.push((format!("{rank}{suit}"), color));
        }
    }
    pile(t, "Deck", "#357", 560.0, 390.0, deck);
}

fn colours(t: &mut Table) {
    let mut deck = Vec::new();
    // Each colour also has a shape, for players who can't tell the colours apart.
    for (color, shape) in [("#c22", "●"), ("#8a5d00", "▲"), ("#1f7a1f", "■"), ("#25b", "◆")] {
        deck.push((format!("0 {shape}"), color));
        for face in ["1", "2", "3", "4", "5", "6", "7", "8", "9", "Skip", "Turn", "+2"] {
            deck.push((format!("{face} {shape}"), color));
            deck.push((format!("{face} {shape}"), color));
        }
    }
    for _ in 0..4 {
        deck.push(("Any".into(), "#222"));
        deck.push(("Any +4".into(), "#222"));
    }
    pile(t, "Deck", "#623", 560.0, 390.0, deck);
}

fn hexes(t: &mut Table) {
    let mut land: Vec<(&str, &str)> = [
        (4, ("Forest", "#2e6b3a")),
        (4, ("Meadow", "#8bc34a")),
        (4, ("Farm", "#e3b93c")),
        (3, ("Claypit", "#b8613a")),
        (3, ("Quarry", "#7d858c")),
        (1, ("Waste", "#d8c79a")),
    ]
    .iter()
    .flat_map(|&(n, l)| std::iter::repeat_n(l, n))
    .collect();
    land.shuffle(&mut rand::rng());
    let mut numbers = vec![2, 3, 3, 4, 4, 5, 5, 6, 6, 8, 8, 9, 9, 10, 10, 11, 11, 12];
    numbers.shuffle(&mut rand::rng());

    let mut robber = (0.0, 0.0);
    for (row, len) in [3, 4, 5, 4, 3].into_iter().enumerate() {
        for col in 0..len {
            let x = 640.0 - len as f64 * 60.0 + col as f64 * 120.0;
            let y = 180.0 + row as f64 * 104.0;
            let (name, color) = land.pop().expect("19 tiles for 19 places");
            place(t, "hex", (x, y, 120.0, 138.0), name, color);
            t.items.last_mut().expect("just added").locked = true;
            if name == "Waste" {
                robber = (x + 43.0, y + 52.0);
            }
        }
    }
    // Numbers go on after all tiles so they stay on top.
    let tiles: Vec<(f64, f64)> = t.items.iter().filter(|i| i.label != "Waste").map(|i| (i.x, i.y)).collect();
    for (x, y) in tiles {
        let n = numbers.pop().expect("18 numbers for 18 tiles");
        place(t, "number", (x + 37.0, y + 46.0, 46.0, 46.0), &n.to_string(), "#f4ecd8");
        t.items.last_mut().expect("just added").locked = true;
    }
    place(t, "piece", (robber.0, robber.1, 34.0, 34.0), "Thief", "#111");

    let mut ports = ["3:1", "3:1", "3:1", "3:1", "Wood 2:1", "Wool 2:1", "Grain 2:1", "Clay 2:1", "Ore 2:1"];
    ports.shuffle(&mut rand::rng());
    // Harbours sit off nine coastal edges: (tile, direction from its middle in degrees).
    let coast = [(0, 240), (1, 300), (6, 300), (11, 0), (15, 60), (17, 60), (16, 120), (12, 180), (3, 180)];
    let tiles: Vec<(f64, f64)> = t.items.iter().filter(|i| i.kind == "hex").map(|i| (i.x + 60.0, i.y + 69.0)).collect();
    for (label, (tile, angle)) in ports.iter().zip(coast) {
        let (sin, cos) = f64::from(angle).to_radians().sin_cos();
        let (x, y) = (tiles[tile].0 + 102.0 * cos, tiles[tile].1 + 102.0 * sin);
        place(t, "port", (x - 32.0, y - 32.0, 64.0, 64.0), label, "#f4e6c4");
        let port = t.items.last_mut().expect("just added");
        // Points back at the island, for the pier.
        (port.rot, port.locked) = ((angle + 180) % 360, true);
    }

    // Enlarge the whole board around its middle so it is easy to read.
    for i in &mut t.items {
        (i.x, i.y) = (640.0 + (i.x - 640.0) * 1.25, 457.0 + (i.y - 457.0) * 1.25);
        (i.w, i.h) = (i.w * 1.25, i.h * 1.25);
    }

    // Under the tiles: the sea, then a slightly larger sandy tile behind each land tile.
    let land: Vec<(f64, f64, f64, f64)> = t.items.iter().filter(|i| i.kind == "hex").map(|i| (i.x, i.y, i.w, i.h)).collect();
    let mut base = vec![item(t, "sea", (130.0, 30.0, 1020.0, 854.0), "Sea", "#1d86c8")];
    for (x, y, w, h) in land {
        base.push(item(t, "beach", (x - w * 0.14, y - h * 0.14, w * 1.28, h * 1.28), "Beach", "#e9d29a"));
    }
    for i in &mut base {
        i.locked = true;
    }
    t.items.splice(0..0, base);

    for (name, back, x) in [
        ("Wood", "#2e6b3a", 300.0),
        ("Wool", "#6a9a32", 390.0),
        ("Grain", "#a8861f", 480.0),
        ("Clay", "#8f4527", 570.0),
        ("Ore", "#565d63", 660.0),
    ] {
        pile(t, name, back, x, 888.0, vec![(name.to_string(), back); 19]);
    }
    let mut dev = Vec::new();
    for (n, text) in [
        (14, "Guard: move the thief"),
        (5, "Monument: 1 point"),
        (2, "Pathfinder: 2 free roads"),
        (2, "Windfall: take 2 resources"),
        (2, "Tithe: name a resource, others hand it over"),
    ] {
        dev.extend(std::iter::repeat_n((text.to_string(), "#534"), n));
    }
    pile(t, "Fortune", "#534", 780.0, 888.0, dev);

    for (p, color) in PLAYER_COLOURS[..4].iter().enumerate() {
        let top = 30.0 + p as f64 * 210.0;
        for i in 0..15 {
            let (col, row) = ((i % 5) as f64, (i / 5) as f64);
            place(t, "road", (1160.0 + col * 62.0, top + row * 22.0, 58.0, 16.0), "Road", color);
        }
        for i in 0..5 {
            place(t, "piece", (1150.0 + i as f64 * 48.0, top + 72.0, 42.0, 42.0), "Settlement", color);
        }
        for i in 0..4 {
            place(t, "piece", (1150.0 + i as f64 * 64.0, top + 122.0, 56.0, 56.0), "City", color);
        }
    }
    place(t, "die", (900.0, 916.0, 56.0, 56.0), "1", "#fff6dc");
    place(t, "die", (970.0, 916.0, 56.0, 56.0), "1", "#fff6dc");
}

/// Centre of the property board.
pub const BOARD_MIDDLE: (f64, f64) = (492.0, 492.0);

/// Stations and utilities can be bought but not built on.
fn is_utility(name: &str) -> bool {
    matches!(name, "Wind Farm" | "Reservoir")
}

/// The 40 squares, clockwise from the bottom right. A price of 0 means it cannot be bought.
const SPACES: [(&str, &str, u32); 40] = [
    ("Start +200", "#cfc", 0),
    ("Mill Lane", "#8d5a3b", 60),
    ("Town Fund", "#fd9", 0),
    ("Ferry Road", "#8d5a3b", 60),
    ("Road Tax 200", "#ddd", 0),
    ("South Station", "#999", 200),
    ("Reed Walk", "#9de", 100),
    ("Fortune", "#fbc", 0),
    ("Heron Way", "#9de", 100),
    ("Quay Street", "#9de", 120),
    ("Lockup", "#ccc", 0),
    ("Rose Court", "#d6a", 140),
    ("Wind Farm", "#578", 150),
    ("Tulip Row", "#d6a", 140),
    ("Orchard Gate", "#d6a", 160),
    ("West Station", "#999", 200),
    ("Copper Street", "#e93", 180),
    ("Town Fund", "#fd9", 0),
    ("Forge Alley", "#e93", 180),
    ("Anvil Square", "#e93", 200),
    ("Rest Stop", "#cfc", 0),
    ("Theatre Walk", "#e55", 220),
    ("Fortune", "#fbc", 0),
    ("Gallery Lane", "#e55", 220),
    ("Opera Parade", "#e55", 240),
    ("North Station", "#999", 200),
    ("Sunny Bank", "#fd3", 260),
    ("Amber Rise", "#fd3", 260),
    ("Reservoir", "#578", 150),
    ("Lantern Hill", "#fd3", 280),
    ("Arrest", "#ccc", 0),
    ("Cedar Avenue", "#4a6", 300),
    ("Laurel Drive", "#4a6", 300),
    ("Town Fund", "#fd9", 0),
    ("Magnolia Park", "#4a6", 320),
    ("East Station", "#999", 200),
    ("Fortune", "#fbc", 0),
    ("Crown Terrace", "#47c", 350),
    ("Harbour Toll 100", "#ddd", 0),
    ("Summit Place", "#47c", 400),
];

fn streets(t: &mut Table) {
    place(t, "board", (20.0, 20.0, 944.0, 944.0), "Board", "#e6d0a0");
    t.items.last_mut().expect("just added").locked = true;

    // Corners are 130 square; the nine squares between them are 76 wide and face inwards.
    for (i, &(name, color, price)) in SPACES.iter().enumerate() {
        let (side, step) = (i / 10, i % 10);
        let back = if step == 0 { 899.0 } else { 964.0 - 130.0 - 76.0 * (step as f64 - 0.5) };
        let forth = if step == 0 { 85.0 } else { 20.0 + 130.0 + 76.0 * (step as f64 - 0.5) };
        let (cx, cy) = match side {
            0 => (back, 899.0),
            1 => (85.0, back),
            2 => (forth, 85.0),
            _ => (899.0, forth),
        };
        let (w, h) = if step == 0 { (130.0, 130.0) } else { (76.0, 130.0) };
        let label = if price > 0 { format!("{name}\n{price}") } else { name.to_string() };
        place(t, "space", (cx - w / 2.0, cy - h / 2.0, w, h), &label, color);
        let square = t.items.last_mut().expect("just added");
        square.locked = true;
        square.street = price > 0 && !name.ends_with("Station") && !is_utility(name);
        // The sides are turned; the top row stays upright so it can still be read.
        square.rot = if step == 0 { 0 } else { [0, 90, 0, 270][side] };
    }

    place(t, "title", (262.0, 442.0, 460.0, 100.0), "Street Trader", "#1f4e6b");
    let title = t.items.last_mut().expect("just added");
    title.locked = true;
    place(t, "note", (180.0, 690.0, 330.0, 124.0), "Colour set: rent x2\nHouses: x5 / x15 / x30 / x40\nHotel: x50\nArrest sends you to the Lockup", "");
    t.items.last_mut().expect("just added").locked = true;

    // Title cards lie face up so anyone can take the one they buy.
    let deeds: Vec<_> = SPACES.iter().filter(|s| s.2 > 0).collect();
    for (i, &&(name, color, price)) in deeds.iter().enumerate() {
        let (x, y) = (990.0 + (i % 7) as f64 * 86.0, 20.0 + (i / 7) as f64 * 134.0);
        let rent = if name.ends_with("Station") {
            "Rent 25\n2 stations 50\n3 stations 100\n4 stations 200".to_string()
        } else if is_utility(name) {
            "Rent: dice x4\nWith both: dice x10".to_string()
        } else {
                let r = price / 10;
                format!(
                    "Rent {r}, set {}\n1-4 houses:\n{}/{}/{}/{}\nHotel {}\nHouses cost {}",
                    r * 2, r * 5, r * 15, r * 30, r * 40, r * 50, price / 2
                )
        };
        place(t, "card", (x, y, 84.0, 128.0), &format!("{name}\n{price}\n{rent}"), color);
    }

    let fortune = [
        "Go to Start and collect your 200", "Caught in a raid: go to the Lockup", "Lockup pass: keep until used",
        "Wrong turn: go back 2 squares", "Noisy party: pay 25", "Your kite shop booms: collect 60",
        "Catch a train: go to the nearest station", "Visit Summit Place", "Storm damage: pay 20 per house, 90 per hotel",
        "Pie contest winner: collect 75", "Visit Rose Court", "Street party: give each player 20",
        "Found a coin jar: collect 35", "Bicycle repairs: pay 30", "Visit Opera Parade",
        "Meter check: go to the nearest utility",
    ];
    let fund = [
        "Charity raffle win: collect 120", "Dentist visit: pay 60", "Yard sale: collect 30",
        "Lockup pass: keep until used", "Unpaid fines: go to the Lockup", "Your birthday: each player gives you 15",
        "Great aunt's gift: collect 90", "Evening class: pay 40", "Best window box: collect 20",
        "Old savings bond: collect 110", "Broken boiler: pay 80", "Dog walking wages: collect 15",
        "Pavement levy: pay 30 per house, 80 per hotel", "Flood cover pays out: collect 70",
        "Go to Start and collect your 200", "Market stall: collect 45",
    ];
    let deck = |texts: [&str; 16], color: &'static str| texts.map(|s| (s.to_string(), color)).to_vec();
    pile(t, "Fortune", "#c2571a", 230.0, 220.0, deck(fortune, "#c2571a"));
    pile(t, "Town Fund", "#2d6f8e", 674.0, 652.0, deck(fund, "#2d6f8e"));

    for i in 0..32 {
        let (x, y) = (990.0 + (i % 16) as f64 * 37.0, 580.0 + (i / 16) as f64 * 34.0);
        place(t, "piece", (x, y, 24.0, 24.0), "House", "#1f9d55");
    }
    for i in 0..12 {
        place(t, "piece", (990.0 + i as f64 * 49.0, 656.0, 38.0, 38.0), "Hotel", "#d0342c");
    }
    let shapes = ["Car", "Hat", "Boat", "Bell", "Key", "Mug", "Crown", "Rocket"];
    for (i, (shape, color)) in shapes.iter().zip(PLAYER_COLOURS).enumerate() {
        place(t, "token", (990.0 + i as f64 * 52.0, 726.0, 42.0, 42.0), shape, color);
    }
    place(t, "die", (990.0, 800.0, 56.0, 56.0), "1", "#fff");
    place(t, "die", (1060.0, 800.0, 56.0, 56.0), "1", "#fff");
}
