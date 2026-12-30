# Characters

Every live conversation gets one piece. This file is the design, and the contract between `web/characters.js`, `web/choreography.js`, `web/theme.js` and the page.

## Direction: turned wood, dipped in lacquer

Boardlings are **game pieces**: small shapes turned on a lathe, left in bare wood and dipped or ringed in one colour of lacquer. A board has pieces, and these are the ones that move the cards.

- **Material.** Pale wood (maple, birch, beech, cherry, oak) with a soft highlight down one side, a few grain lines and turned grooves. One lacquer colour per piece, glossy, always a dip or a ring that follows the lathe. No outline drawing, no texture, no gradient beyond the roundness of the wood.
- **Form.** Every piece is a solid of revolution: symmetric around its axis, flat on its base. Nothing is attached to it. No limbs, no clothes, no props.
- **Gaze.** Two small ink dots set in the bare wood, with a pin of light. The lacquer never covers the face and never sits on top of the head. There is no mouth: mood is in the eyes and in how the piece stands.
- **What changes from one to the next.** Only the turned silhouette, the wood, the lacquer colour and where it was dipped. Eleven silhouettes: `peg`, `pawn`, `spool`, `bell`, `skittle`, `stack`, `bead`, `cone`, `barrel`, `goblet`, `finial`.
- **How they move.** They are rigid. They never squash or stretch: they rock on the base, tip onto its edge, hop, and settle with a damped wobble, the way a piece does when a hand lets go of it.

At 28 px the grain, grooves and gloss are dropped and the eyes and marks are drawn larger. Silhouette plus dip is enough to tell them apart.

## States

The state is in the pose and in a mark, never in colour alone.

| `data-state` | Pose | Mark |
|---|---|---|
| `idle` | upright and still; blinks, glances | none |
| `working` | rocks on its base, eyes on the card | a bead circles the piece |
| `waiting` | tipped on the edge of its base, eyes up; knocks twice now and then | a ring above the head |
| `away` | knocked over, asleep, colour drained | none |

`react(el, "happy")` is a hop with smiling eyes. `react(el, "sad")` is a slow droop with lowered eyes. Both return to the state underneath.

## Using them

```js
import { KINDS, kindFor, create, react, wordmark } from "./characters.js";

const piece = create(kindFor(agent.id), { size: 96 }); // 28 in a list, 64 there while it works, 96 on a card
piece.dataset.state = agent.state;                     // idle | working | waiting | away
piece.setAttribute("aria-label", `${agent.name}, ${agent.state}`);
```

`kindFor(id)` is a fixed hash: the same conversation always gets the same piece. `wordmark({ height })` returns the name as an SVG that takes the text colour around it. Load `characters.css` once.

## Choreography

All scripted motion runs on one `requestAnimationFrame` clock in `choreography.js`. Ambient loops (blink, rock, bead) are CSS keyframes on `transform` and `opacity`. Every function returns a Promise. With `prefers-reduced-motion`, or while the tab is hidden, each call applies its final state at once and the loops stop; the poses and marks stay.

| Call | What happens |
|---|---|
| `workOn(card, piece)` | The card opens a lane on its leading side, the piece's square. The piece is set down on it from above, lands, wobbles and starts working. |
| `carry(card, from, to, piece)` | The card lifts and slides, level, from `from` to `to` (rectangles; `to` defaults to where the card is now). Going sideways, the piece hops off its square and shoves the card from behind in small hops. Going up or down, it rides along. |
| `settle(card, piece)` | The card drops with a clack, the piece hops back on its square and rocks to rest. Call it after `carry`. |
| `complete(card)` | A seal is stamped on the card's corner, the card gives under it, the piece cheers. The seal stays. |
| `sendBack(card)` | The card recoils, a return mark is drawn on its corner, the piece droops. |
| `seat(card, piece)` · `mark(card, kind)` · `clearMark(card)` · `leave(card)` | The same end states with no motion, and the piece being picked up. |

A move is first-last-invert-play:

```js
const from = card.getBoundingClientRect();
column.append(card);
await carry(card, from, card.getBoundingClientRect(), piece);
await settle(card, piece);
```

What the page has to respect:

- The card must not clip its content (`overflow: visible`): the piece steps outside it to push.
- During a trip the card is `position: fixed` and a hidden `.bl-slot` holds its place.
- A card with a piece has `data-bl-worker` and `--bl-piece`; the lane is 70% of the piece's size. A stamped card has `data-bl-outcome="done"` or `"returned"` and a `.bl-seal` in its top trailing corner (`--bl-seal-size`, `--bl-seal-top`, `--bl-seal-end`).
- Nothing here writes a `style` attribute in markup or injects a stylesheet. Positions are set through the CSSOM, which a strict `style-src 'self'` allows.

## Theme

`theme.init()` applies the saved or system theme before the first paint. `theme.toggle(origin)` turns the board over: the screen becomes a checkerboard whose squares flip, one colour and then the other, starting near `origin` (an element, an event or a point). The theme changes underneath and the squares flip away. It sets `data-theme="light" | "dark"` on the root element and remembers the choice.

## Proof

`web-proof/characters.html` shows the eleven in the four states at 96, 48 and 28 px, and a small board with invented data where each movement can be played. Serve the repository root over HTTP and open it; add `?theme=dark`, `?only=sheet`, `?only=board` or `?play=1`.
