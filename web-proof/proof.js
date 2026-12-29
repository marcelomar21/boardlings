// Proof page for the characters: the full sheet and a small board with invented
// data where every movement can be played. Query: ?theme=dark|light,
// ?only=sheet|board, ?play=1.

import { KINDS, STATES, create, kindFor, react, wordmark } from "../web/characters.js";
import { carry, complete, leave, mark, seat, sendBack, settle, still, tween, workOn } from "../web/choreography.js";
import * as theme from "../web/theme.js";

const query = new URLSearchParams(location.search);
theme.init(query.get("theme"));

const el = (tag, className, text) => {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
};
const pause = (ms) => (still() ? Promise.resolve() : new Promise((done) => setTimeout(done, ms)));

// ---------- header ----------

document.getElementById("brand").append(create("peg", { size: 34 }), wordmark({ height: 26 }));
const themeButton = document.getElementById("theme");
themeButton.addEventListener("click", () => theme.toggle(themeButton));

const only = query.get("only");
if (only === "sheet") document.getElementById("board-part").hidden = true;
if (only === "board") document.getElementById("sheet-part").hidden = true;

// ---------- the sheet ----------

const sheet = document.getElementById("sheet");
const head = el("div", "sheet-row sheet-head");
head.append(el("span", null, ""), ...STATES.map((state) => el("span", null, state)));
sheet.append(head);
for (const kind of KINDS) {
  const row = el("div", "sheet-row");
  row.append(el("div", "kind-name", kind));
  for (const state of STATES) {
    const cell = el("div", "cell");
    cell.append(el("span", "cell-state", state));
    const smaller = el("span", "cell-smaller");
    smaller.append(create(kind, { size: 48, state }), create(kind, { size: 28, state }));
    cell.append(create(kind, { size: 96, state }), smaller);
    row.append(cell);
  }
  sheet.append(row);
}

// ---------- the board ----------

const COLUMNS = [["next", "Next"], ["working", "Working"], ["waiting", "Waiting for you"], ["done", "Done"]];
const WORDS = { idle: "Idle", working: "Working", waiting: "Waiting for you", away: "Away" };

// Conversation ids picked so that the demo shows five different pieces.
// The piece always comes from kindFor(id), as it will in the product.
const ids = [];
for (let i = 1; ids.length < 5; i++) {
  const id = `conversation-${i}`;
  if (!ids.some((other) => kindFor(other) === kindFor(id))) ids.push(id);
}

const seed = () => ({
  agents: [
    { id: ids[0], name: "Sign-in flake", state: "working", step: "Running the suite", card: "c3" },
    { id: ids[1], name: "CSV export", state: "working", step: "Writing the tests", card: "c4" },
    { id: ids[2], name: "Build cache", state: "waiting", step: "Needs your answer", card: "c5" },
    { id: ids[3], name: "Image diet", state: "idle", step: "Nothing assigned", card: null },
    { id: ids[4], name: "Nightly checks", state: "away", step: "Back at 02:00", card: null },
  ],
  cards: [
    { id: "c1", column: "next", title: "Trim the container image", note: "Drop the build tools from the final stage." },
    { id: "c2", column: "next", title: "Write the release notes", note: "Group the changes by what people will notice." },
    { id: "c3", column: "working", title: "Fix the flaky sign-in test", note: "Fails one run in twenty on a slow clock." },
    { id: "c4", column: "working", title: "Add CSV export", note: "The orders table, with the filters applied." },
    { id: "c5", column: "waiting", title: "Upgrade the build cache", note: "Two ways to key it. Which one?" },
    { id: "c6", column: "done", title: "Document the API", note: "Every route has an example now.", outcome: "done" },
  ],
});

const board = document.getElementById("board");
const pieceSize = () => (matchMedia("(max-width: 760px)").matches ? 72 : 96);
let view;

function render() {
  const data = seed();
  view = { agents: new Map(), cards: new Map(), columns: new Map() };
  board.replaceChildren();

  const side = el("aside", "agents");
  side.append(el("div", "agents-title", "Agents"));
  const list = el("div", "agents-list");
  side.append(list);
  for (const agent of data.agents) {
    const row = el("div", "agent");
    const mini = create(kindFor(agent.id), { size: 28, state: agent.state });
    const state = el("span", "agent-state", `${WORDS[agent.state]} · ${agent.step}`);
    row.append(mini, el("span", "agent-name", agent.name), state);
    list.append(row);
    view.agents.set(agent.id, { ...agent, mini, stateText: state, piece: null });
  }
  board.append(side);

  for (const [key, title] of COLUMNS) {
    const column = el("section", "column");
    const heading = el("div", "column-title");
    const count = el("span", "count", "0");
    heading.append(el("span", null, title), count);
    const cards = el("div", "cards");
    column.append(heading, cards);
    board.append(column);
    view.columns.set(key, { cards, count });
  }

  for (const card of data.cards) {
    const node = el("article", "card");
    node.dataset.id = card.id;
    node.append(el("h3", null, card.title), el("p", null, card.note));
    view.columns.get(card.column).cards.append(node);
    view.cards.set(card.id, { ...card, node });
    if (card.outcome) mark(node, card.outcome);
    const agent = data.agents.find((a) => a.card === card.id);
    if (agent) {
      const piece = create(kindFor(agent.id), { size: pieceSize(), state: agent.state });
      seat(node, piece);
      view.agents.get(agent.id).piece = piece;
    }
  }
  recount();
}

function recount() {
  for (const { cards, count } of view.columns.values()) count.textContent = String(cards.children.length);
}

function setAgent(id, state, step) {
  const agent = view.agents.get(id);
  agent.state = state;
  agent.step = step;
  agent.mini.dataset.state = state;
  if (agent.piece) agent.piece.dataset.state = state;
  agent.stateText.textContent = `${WORDS[state]} · ${step}`;
}

// Moves a card to the end of another column. The neighbours that have to close
// the gap slide on the same clock; the card itself is carried and settled.
async function move(cardId, columnKey, piece) {
  const card = view.cards.get(cardId);
  const others = [...board.querySelectorAll(".card")].filter((node) => node !== card.node);
  const before = new Map(others.map((node) => [node, node.getBoundingClientRect()]));
  const from = card.node.getBoundingClientRect();
  view.columns.get(columnKey).cards.append(card.node);
  card.column = columnKey;
  recount();
  for (const node of others) {
    const shift = before.get(node).top - node.getBoundingClientRect().top;
    if (Math.abs(shift) < 1) continue;
    tween(320, (e) => { node.style.transform = e === 1 ? "" : `translateY(${(shift * (1 - e)).toFixed(1)}px)`; }, (p) => 1 - (1 - p) ** 3);
  }
  await carry(card.node, from, card.node.getBoundingClientRect(), piece);
  await settle(card.node, piece);
}

const actions = {
  async place() {
    const agent = view.agents.get(ids[3]);
    const card = view.cards.get("c1");
    if (agent.piece) {
      await leave(card.node, agent.piece);
      agent.piece = null;
    }
    agent.piece = create(kindFor(agent.id), { size: pieceSize(), state: "idle" });
    await workOn(card.node, agent.piece);
    setAgent(agent.id, "working", "Reading the build file");
  },
  async carry() {
    const agent = view.agents.get(ids[1]);
    const card = view.cards.get("c4");
    if (card.column === "working") {
      await move("c4", "waiting", agent.piece);
      setAgent(agent.id, "waiting", "Needs your answer");
    } else {
      await move("c4", "working", agent.piece);
      setAgent(agent.id, "working", "Writing the tests");
    }
  },
  async complete() {
    const agent = view.agents.get(ids[0]);
    const card = view.cards.get("c3");
    if (card.column === "done") return;
    await complete(card.node);
    await pause(500);
    await move("c3", "done", agent.piece);
    await pause(250);
    await leave(card.node, agent.piece);
    agent.piece = null;
    setAgent(agent.id, "idle", "Nothing assigned");
  },
  async back() {
    const agent = view.agents.get(ids[2]);
    const card = view.cards.get("c5");
    if (card.column !== "working") await move("c5", "working", agent.piece);
    setAgent(agent.id, "working", "Trying the other key");
    await sendBack(card.node);
  },
  async happy() {
    await Promise.all([...board.querySelectorAll(".bl")].map((piece) => react(piece, "happy")));
  },
  async sad() {
    await Promise.all([...board.querySelectorAll(".bl")].map((piece) => react(piece, "sad")));
  },
  async reset() {
    render();
  },
  async play() {
    render();
    await pause(900);
    await actions.place();
    await pause(350);
    await move("c1", "working", view.agents.get(ids[3]).piece);
    await pause(500);
    await actions.carry();
    await pause(600);
    await actions.complete();
    await pause(500);
    await actions.back();
    await pause(1300);
    await theme.toggle(themeButton);
    await pause(1200);
    document.documentElement.dataset.played = "1";
  },
};

const controls = document.getElementById("controls");
let running = false;
async function run(name) {
  if (running || !actions[name]) return;
  running = true;
  for (const button of controls.children) button.disabled = true;
  try {
    await actions[name]();
  } finally {
    running = false;
    for (const button of controls.children) button.disabled = false;
  }
}
controls.addEventListener("click", (event) => {
  const button = event.target.closest("[data-do]");
  if (button) run(button.dataset.do);
});

render();
if (query.get("play")) run("play");
