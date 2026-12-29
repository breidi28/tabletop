# Tabletop

A small open-source virtual table for playing board and card games with friends.
One person runs the program; everyone else just opens a link in a browser.

It moves pieces and keeps hands private. It does **not** enforce rules: you do that yourselves, as at a real table.

Included: playing cards (Go Fish), colour cards, a hex settlement game and a street trading game.
The names, art and card text are original.

## Play on your own PC

```powershell
cargo run --release
```

Open the `http://localhost:3000/?key=...` link it prints.

## Play with friends who are away ($0)

Install Cloudflare's tunnel tool once:

```powershell
winget install Cloudflare.cloudflared
```

With the game running, open a second terminal:

```powershell
cloudflared tunnel --url http://localhost:3000
```

It prints an address ending in `trycloudflare.com`. Send friends that address **followed by the same `/?key=...`** as your own link.

- Anyone who has the full link can join, so share it privately.
- The address and key change each time you restart.
- The table is saved to `tabletop-<port>.save.json`, so a restart carries on where you were. Delete the file for a clean start. It holds everyone's hidden cards, so do not share it.
- On a new address, friends type the same name as before to get their seat, cards and money back. So anyone with the link can sit in an away player's seat by typing their name.
- When all 8 seats are used, a newcomer gets the one that has been empty longest, without its cards or money.
- Quick tunnels are free with no account, but come with no uptime guarantee.

On the same home network, or over Tailscale or a similar VPN, run `cargo run --release -- --lan` instead and use your PC's IP address. Traffic is not encrypted on a plain home network.

Set the `PORT` environment variable to use a port other than 3000.

## Controls

- The start menu lets you set your name, join the table or start a different game. **Menu** brings it back.
- Drag pieces to move them. Drag a card from your hand onto the table to play it (hold Shift for face down).
- Drag from a pile to your hand to draw, or onto the table to lay a card there. Drag a card back onto its own pile to return it, onto a player's name to give it, or from the table into your hand to take it.
- **Roll dice** throws both dice at once. In the hex game roads snap to tile edges, and settlements and cities to corners. In the street game tokens snap onto squares, and houses and hotels onto a street's colour band.
- Scroll or use **+** and **−** to zoom, and drag the felt to move around; **Fit** shows everything again.
- **↶** undoes the last move, for everyone. Dice throws cannot be undone.
- In the street game your money is shown as banknotes. Tap notes to make an amount, then pay a player or the bank, or take it from the bank. Or drag one note onto a player's name or the Bank.
- Title cards in a hand show as coloured dots by the owner's name; **Log** lists everyone's money and titles.
- Click a piece, card or pile to see what you can do with it. On touch screens you can drag too, or tap a card in your hand and use the buttons.
- Arrow keys move the selected piece; on the property board tokens and buildings jump from square to square. **Rotate** turns things by 90°.
- Hover over a card in your hand to enlarge it. Select a card on the table to see it large. **Esc** closes panels.
- **Log** shows recent actions and, in games with points, sets how much `+`/`−` change a score. Select a deck to draw or deal.

Up to 8 players. The hex game has pieces for 4.

## Development

```powershell
cargo test
node --test
```

- `src/table.rs`: what players can do, and what each one is allowed to see
- `src/games.rs`: the game layouts (a new game also needs a `GAMES` entry in the page)
- `src/main.rs`: web server
- `static/index.html`: browser client

MIT licensed.
