//! Starting layouts. All names and card text are our own.

use rand::seq::SliceRandom;

use crate::table::{Item, Pile, Table};

const PLAYER_COLOURS: [&str; 8] =
    ["#d33", "#27c", "#eee", "#e80", "#393", "#82a", "#222", "#e6b"];

fn item(t: &mut Table, kind: &'static str, (x, y, w, h): (f64, f64, f64, f64), label: &str, color: &str) -> Item {
    Item {
        id: t.fresh_id(),
        kind,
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

fn place(t: &mut Table, kind: &'static str, rect: (f64, f64, f64, f64), label: &str, color: &str) {
    let i = item(t, kind, rect, label, color);
    t.items.push(i);
}

/// Adds a face-down, shuffled pile of (label, colour) cards.
fn pile(t: &mut Table, name: &'static str, back: &'static str, x: f64, y: f64, cards: Vec<(String, &str)>) {
    let index = t.piles.len();
    let (w, h) = if matches!(t.game, "cards" | "colours") { (100.0, 140.0) } else { (80.0, 112.0) };
    let cards = cards
        .into_iter()
        .map(|(label, color)| {
            let mut c = item(t, "card", (x, y, w, h), &label, color);
            c.up = false;
            c.home = Some(index);
            c
        })
        .collect();
    t.piles.push(Pile { name, back, x, y, cards });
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
    (t.game, t.score_name, t.start_score) = (game, score_name, start_score);
    t.items.clear();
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
    pile(t, "Deck", "#357", 600.0, 420.0, deck);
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
    pile(t, "Deck", "#623", 600.0, 420.0, deck);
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
                robber = (x + 43.0, y + 50.0);
            }
        }
    }
    // Numbers go on after all tiles so they stay on top.
    let tiles: Vec<(f64, f64)> = t.items.iter().filter(|i| i.label != "Waste").map(|i| (i.x, i.y)).collect();
    for (x, y) in tiles {
        let n = numbers.pop().expect("18 numbers for 18 tiles");
        place(t, "number", (x + 37.0, y + 74.0, 46.0, 46.0), &n.to_string(), "#f4ecd8");
    }
    place(t, "piece", (robber.0, robber.1, 34.0, 34.0), "Thief", "#111");

    let mut ports = ["3:1", "3:1", "3:1", "3:1", "Wood 2:1", "Wool 2:1", "Grain 2:1", "Clay 2:1", "Ore 2:1"];
    ports.shuffle(&mut rand::rng());
    let spots = [(390., 110.), (640., 100.), (850., 180.), (960., 370.), (850., 640.), (640., 720.), (390., 710.), (280., 520.), (280., 300.)];
    for (label, (x, y)) in ports.iter().zip(spots) {
        place(t, "number", (x, y, 64.0, 64.0), label, "#bde");
    }

    for (name, back, x) in [
        ("Wood", "#2e6b3a", 20.0),
        ("Wool", "#6a9a32", 110.0),
        ("Grain", "#a8861f", 200.0),
        ("Clay", "#8f4527", 290.0),
        ("Ore", "#565d63", 380.0),
    ] {
        pile(t, name, back, x, 870.0, vec![(name.to_string(), back); 19]);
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
    pile(t, "Fortune", "#534", 500.0, 870.0, dev);

    for (p, color) in PLAYER_COLOURS[..4].iter().enumerate() {
        let top = 30.0 + p as f64 * 210.0;
        for i in 0..15 {
            let (col, row) = ((i % 5) as f64, (i / 5) as f64);
            place(t, "road", (1150.0 + col * 60.0, top + row * 20.0, 50.0, 12.0), "Road", color);
        }
        for i in 0..5 {
            place(t, "piece", (1150.0 + i as f64 * 45.0, top + 75.0, 32.0, 32.0), "Settlement", color);
        }
        for i in 0..4 {
            place(t, "piece", (1150.0 + i as f64 * 55.0, top + 125.0, 46.0, 46.0), "City", color);
        }
    }
    place(t, "die", (30.0, 30.0, 56.0, 56.0), "1", "#fff");
    place(t, "die", (100.0, 30.0, 56.0, 56.0), "1", "#fff");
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
    for (i, &(name, color, price)) in SPACES.iter().enumerate() {
        let step = (i % 10) as f64;
        let (col, row) = match i / 10 {
            0 => (10.0 - step, 10.0),
            1 => (0.0, 10.0 - step),
            2 => (step, 0.0),
            _ => (10.0, step),
        };
        let label = if price > 0 { format!("{name}\n{price}") } else { name.to_string() };
        place(t, "space", (20.0 + col * 84.0, 20.0 + row * 84.0, 82.0, 82.0), &label, color);
        t.items.last_mut().expect("just added").locked = true;
    }

    place(t, "note", (330.0, 610.0, 510.0, 210.0), "Street rent\nWhole colour set: x2\n1 / 2 / 3 / 4 houses: x5 / x15 / x30 / x40\nHotel: x50\nArrest sends you to the Lockup", "");
    t.items.last_mut().expect("just added").locked = true;

    // Title cards lie face up so anyone can take the one they buy.
    let deeds: Vec<_> = SPACES.iter().filter(|s| s.2 > 0).collect();
    for (i, &&(name, color, price)) in deeds.iter().enumerate() {
        let (x, y) = (960.0 + (i % 7) as f64 * 90.0, 20.0 + (i / 7) as f64 * 138.0);
        let rent = match color {
            "#999" => "Rent 25, doubles\nper station".to_string(),
            "#578" => "Rent: dice x4, or x10 with both".to_string(),
            _ => format!("Rent {}\nHouse costs {}", price / 10, price / 2),
        };
        place(t, "card", (x, y, 88.0, 134.0), &format!("{name}\n{price}\n{rent}"), color);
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
    pile(t, "Fortune", "#a35", 300.0, 300.0, deck(fortune, "#a35"));
    pile(t, "Town Fund", "#a72", 300.0, 480.0, deck(fund, "#a72"));

    for i in 0..32 {
        let (x, y) = (970.0 + (i % 16) as f64 * 36.0, 590.0 + (i / 16) as f64 * 36.0);
        place(t, "piece", (x, y, 28.0, 28.0), "House", "#2a7");
    }
    for i in 0..12 {
        place(t, "piece", (970.0 + i as f64 * 44.0, 672.0, 38.0, 38.0), "Hotel", "#c33");
    }
    for (i, color) in PLAYER_COLOURS.iter().enumerate() {
        place(t, "piece", (1130.0 + i as f64 * 44.0, 732.0, 34.0, 34.0), "Token", color);
    }
    place(t, "die", (970.0, 725.0, 56.0, 56.0), "1", "#fff");
    place(t, "die", (1040.0, 725.0, 56.0, 56.0), "1", "#fff");
}
