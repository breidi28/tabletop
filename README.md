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
- The address and key change each time you restart, and the table is not saved.
- If only the tunnel restarts, friends get new seats at the new address. Their old hands stay stuck until you start a new game.
- Quick tunnels are free with no account, but come with no uptime guarantee.

On the same home network, or over Tailscale or a similar VPN, run `cargo run --release -- --lan` instead and use your PC's IP address. Traffic is not encrypted on a plain home network.

Set the `PORT` environment variable to use a port other than 3000.

## Controls

- Drag pieces to move them. Drag a card from your hand onto the table to play it (hold Shift for face down).
- Click a piece, card or pile to see what you can do with it. On touch screens, tap a card in your hand, then use the buttons.
- Arrow keys move the selected piece. **Rotate** turns roads by 30° (to follow hex edges) and other things by 90°.
- Select a card to see it enlarged in the side panel. **−**, **Fit** and **+** zoom the table; **Esc** clears the selection.
- Set how much `+`/`−` change a score under the players, and how many cards to deal when a deck is selected.
- Click your name at the top to change it; you keep your seat and hand.

Up to 8 players. The hex game has pieces for 4.

## Development

```powershell
cargo test
```

- `src/table.rs`: what players can do, and what each one is allowed to see
- `src/games.rs`: the game layouts (add your own here)
- `src/main.rs`: web server
- `static/index.html`: browser client

MIT licensed.
