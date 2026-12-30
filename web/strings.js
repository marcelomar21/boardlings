// Every sentence the page shows. English by default, Portuguese when the browser asks for it.
const en = {
  skip: "Skip to the board",
  loading: "Opening the board…",
  columns: "Columns", board: "Board",
  colYou: "Needs you", colNext: "Up next", colWorking: "Working", colWaiting: "Waiting", colDone: "Done",
  emptyYou: "Nothing needs you.", emptyNext: "Nothing lined up.", emptyWorking: "No one is working right now.",
  emptyWaiting: "Nothing is waiting.", emptyDone: "Nothing finished yet.", emptySearch: "No match here.",
  showMore: "Show {n} more",
  count: { one: "{n} card", other: "{n} cards" },

  agents: "Agents", agentsNone: "No live agents.", agentFilter: "{name}, {state}. Show only this agent's cards.",
  agentFiltered: "Only cards by {name}", showAll: "Show all",
  stateWorking: "Working", stateWaiting: "Waiting", stateIdle: "Idle", stateAway: "Away",

  spaces: "Spaces", everything: "Everything", spaceMain: "Main", fieldSpace: "Space",
  spaceNeeds: { one: "{name}, {n} card needs you", other: "{name}, {n} cards need you" },
  spaceGone: "This space was deleted.", spaceBroken: "The space {name} did not open. Its cards are not here.",
  placesHead: "Where each project goes", placesHint: "A new project goes to {name}.",

  search: "Search cards", newCard: "New card", theme: "Switch between light and dark",
  liveOn: "Live", liveStarting: "Connecting…", liveRetry: "Reconnecting…", liveError: "Offline",
  sayLost: "Connection lost. Trying again.", sayBack: "Connection is back.",

  signOut: "Sign out", signOutFailed: "You are still signed in. Try again.",
  demo: "Demo",
  demoText: "This is an example with made-up agents. Connect T3 Code to see your own.",
  demoTextOther: "This is an example with made-up agents.",
  demoOff: "Start empty", connectT3: "Connect T3 Code",
  emptyTitle: "The board is empty.", emptyText: "Connect T3 Code to see your agents here, or add a card yourself.",
  demoOn: "See the example",
  lostBar: "T3 Code stopped answering. Its cards may be out of date.",
  expiredBar: "T3 Code needs your approval again.", details: "Details",

  open: "Open", complete: "Mark as done", reopen: "Reopen",
  openConversation: "Open conversation", conversation: "Conversation", openLink: "Open link", link: "Link", newTab: "opens in a new tab",
  reasonInput: "Waiting for your answer", reasonFailed: "Stopped with an error", reasonBackground: "Running in the background",
  pull: "Pull request", pullOpen: "open", pullMerged: "merged", pullClosed: "closed",
  step: "Now",

  sayCreated: "New card: {title}", sayMoved: "{title} moved to {column}", sayDone: "Done: {title}",
  saySentBack: "Sent back: {title}, now in {column}", sayRemoved: "Card removed",

  close: "Close", card: "Card", editCard: "Edit card",
  fieldTitle: "Title", fieldNote: "Note", fieldColumn: "Column", fieldProject: "Project", fieldLink: "Link",
  optional: "optional", linkHint: "Starts with http:// or https://",
  save: "Save", add: "Add card", remove: "Delete", removeAsk: "Delete this card? It cannot be undone.", keep: "Keep it",
  discardAsk: "Close without saving?", discard: "Discard changes", keepEditing: "Keep editing",
  needTitle: "Write a title.", badLink: "Use an address that starts with http:// or https://.",
  changedElsewhere: "This card changed while you were editing. Your text is still here. Save to keep it.",
  goneElsewhere: "This card was removed.",
  mirror: "This card mirrors a conversation in T3 Code. To change it, open the conversation.",
  readOnly: "This card cannot be edited here.",
  onlyYou: "Only you can settle this", waitingFor: "Waiting for {name}", waitingWho: "Say who it is waiting for", nextIs: "Next: {step}",
  dueOn: "Due {day}", dueToday: "Due today", overdue: "Overdue: {day}", inCharge: "In charge: {name}", tagged: "Tag: {tag}",
  draftNeeds: "Draft. Missing: {what}", forAgents: "For an agent",

  whoFor: "Who is it for?", forMe: "For me", forMeHint: "A reminder, or something you do.", forAgent: "For an agent", forAgentHint: "Work that an agent picks up from the queue.",
  missingMark: "missing", readyMark: "ready", exampleIs: "For example: {example}",
  stillMissing: "Still missing: {what}. Save it as a draft now and finish later. No agent takes it until then.",
  allThere: "It is complete. An agent can take it from Up next.",
  addDraft: "Save as a draft", addQueue: "Add to the queue", addedDraft: "Draft saved. It is in Needs you until it is complete.", addedQueue: "Added to the queue.",
  textKept: "Your text is kept. New card brings it back.", textBack: "This is what you were writing.", startOver: "Start over",
  askContext: "Context", askContextLike: "Customers ask for the opening hours by phone. The page does not show them.",
  askDeliver: "What to deliver", askDeliverLike: "A page with the opening hours, linked from the menu.",
  askCheck: "How to check", askCheckLike: "Open the page on a phone: the hours of the seven days are there.",
  fieldNextStep: "Next step", fieldWaitingFor: "Waiting for", fieldWaitingForHint: "The name of a person, or of what it waits for.",
  fieldDue: "Due date", fieldAssignee: "In charge", fieldTags: "Tags", fieldTagsHint: "With a comma between them.",
  more: "More", about: "About this card",

  spaceSettings: "Space settings", settingsAsk: "What a card for an agent has to say",
  settingsAskHint: "A card without all of it stays as a draft, and no agent takes it. This also holds for the cards already in the queue.",
  askName: "Question {n}", askLike: "Example for question {n}", askAdd: "Add a question", askRemove: "Remove question {n}", askNeedsName: "Write the question, or remove it.",
  settingsYou: "What only you can settle", settingsYouHint: "A card that nobody has started, with this tag and with you in charge, goes to Needs you. No agent takes it from the queue. Leave both empty to turn it off.",
  fieldOwner: "Your name, as on the cards", fieldPersonTag: "Tag that asks for a person", settingsHalf: "Fill in both, or leave both empty.",
  errRefused: "One of these values does not fit. Your text is still here.",

  agent: "Agent", model: "Model", state: "State", created: "Created", updated: "Updated", finished: "Finished",
  saved: "Saved.", added: "Added.", removed: "Deleted.", completed: "Done: {title}", undo: "Undo",

  err0: "Boardlings is not answering. Is it still running?", err401: "Enter the access key again.",
  err403: "Boardlings refused this request.", err404: "This card no longer exists.",
  err409: "This card changed or cannot be edited here.", err413: "That is too long.", err429: "Too many requests. Wait a moment.",
  err503: "Boardlings is busy. Try again.", errOther: "That did not work. Nothing was changed.",
  openFailed: "The board did not open", retry: "Try again", staleBar: "Could not refresh. What you see may be out of date.",

  t3Title: "T3 Code",
  t3Off: "Not connected", t3Approve: "Waiting for approval", t3On: "Connected", t3Lost: "Not answering", t3Again: "Approval expired",
  t3NotFoundHead: "T3 Code was not found", t3NotFoundText: "Open T3 Code on this computer, then look again.",
  t3FoundHead: "T3 Code is running", t3FoundText: "T3 Code opens in a new tab and asks for your approval. Choose “Read only”.",
  t3ConnectingHead: "Approve in T3 Code", t3ConnectingText: "Choose “Read only” in the T3 Code tab. This page updates by itself.",
  t3ConnectedHead: "Connected", t3ConnectedText: { one: "Showing {n} conversation.", other: "Showing {n} conversations." },
  t3LostHead: "T3 Code is not answering", t3LostText: "Boardlings keeps trying. If T3 Code is closed, open it.",
  t3ExpiredHead: "The approval expired", t3ExpiredText: "Connect again to keep the board up to date.",
  t3Since: "Since {when}", t3Address: "Address", t3AddressHint: "If T3 Code uses another address on this computer, type it here.",
  t3AddressBad: "Use an address on this computer, such as http://localhost:3773.",
  t3Look: "Look again", t3NoAnswer: "No T3 Code answered at this address.",
  t3Example: "This is the example board. To connect T3 Code, start Boardlings again without “demo”.", t3OpenAgain: "Open the approval page", t3Restart: "Start again", t3ConnectAgain: "Connect again",
  t3BadUrl: "T3 Code gave an address outside this computer, so it was not opened.",
  t3CodeHead: "If T3 Code asks for a code",
  t3Code1: "In T3 Code, open Settings → Sharing & access and create a code.", t3Code2: "Or run this in a terminal:",
  t3Code3: "Type the code on the T3 Code page. Boardlings never asks for it.",
  t3ReadsHead: "What Boardlings reads",
  t3Reads: ["Title, state and dates", "Whether it waits for your answer", "Project", "Agent and model", "Pull requests", "Link to the conversation", "How many background tasks and subagents it has"],
  t3NeverHead: "What it never reads", t3Never: ["Messages", "Code", "Files", "Keys"],
  t3Local: "Boardlings sends nothing out.",
  t3LocalBut: "An agent you give a key to can read this board. So can a device with your access key.",
  t3Disconnect: "Disconnect", t3DisconnectAsk: "Disconnect T3 Code? Its cards leave this board. Your own cards stay.", t3Stay: "Stay connected",
  t3Gone: "Disconnected. The permission was removed from T3 Code.",
  t3GoneHalf: "Disconnected here. T3 Code did not answer, so remove Boardlings there too: Settings → Sharing & access.",
  t3Legal: "Works with T3 Code. Not affiliated with or endorsed by T3 Code.",

  enterTitle: "Enter the access key", enterText: "This board asks for a key, so that only people who have it can open it.",
  enterLabel: "Access key", enterHint: "It was shown once in the terminal. Lost it? Start Boardlings with --new-access-key.", enterGo: "Open the board",
  enterEmpty: "Type the key.", enterWrong: "That key did not work.", enterSlow: "Too many tries. Wait a minute.",
};

const pt = {
  skip: "Ir para o painel",
  loading: "Abrindo o painel…",
  columns: "Colunas", board: "Painel",
  colYou: "Com você", colNext: "A seguir", colWorking: "Fazendo", colWaiting: "Esperando", colDone: "Feito",
  emptyYou: "Nada depende de você.", emptyNext: "Nada na fila.", emptyWorking: "Ninguém trabalhando agora.",
  emptyWaiting: "Nada esperando.", emptyDone: "Nada concluído ainda.", emptySearch: "Nada encontrado aqui.",
  showMore: "Mostrar mais {n}",
  count: { one: "{n} cartão", other: "{n} cartões" },

  agents: "Agentes", agentsNone: "Nenhum agente ativo.", agentFilter: "{name}, {state}. Mostrar só os cartões deste agente.",
  agentFiltered: "Só os cartões de {name}", showAll: "Mostrar todos",
  stateWorking: "Trabalhando", stateWaiting: "Esperando", stateIdle: "Livre", stateAway: "Fora",

  spaces: "Espaços", everything: "Tudo", spaceMain: "Principal", fieldSpace: "Espaço",
  spaceNeeds: { one: "{name}, {n} cartão com você", other: "{name}, {n} cartões com você" },
  spaceGone: "Este espaço foi apagado.", spaceBroken: "O espaço {name} não abriu. Os cartões dele não estão aqui.",
  placesHead: "Para onde vai cada projeto", placesHint: "Um projeto novo vai para {name}.",

  search: "Buscar cartões", newCard: "Novo cartão", theme: "Alternar entre claro e escuro",
  liveOn: "Ao vivo", liveStarting: "Conectando…", liveRetry: "Reconectando…", liveError: "Sem conexão",
  sayLost: "Sem conexão. Tentando de novo.", sayBack: "Conexão de volta.",

  signOut: "Sair", signOutFailed: "Você ainda não saiu. Tente de novo.",
  demo: "Demo",
  demoText: "Este é um exemplo com agentes inventados. Conecte o T3 Code para ver os seus.",
  demoTextOther: "Este é um exemplo com agentes inventados.",
  demoOff: "Começar vazio", connectT3: "Conectar o T3 Code",
  emptyTitle: "O painel está vazio.", emptyText: "Conecte o T3 Code para ver seus agentes aqui, ou crie um cartão.",
  demoOn: "Ver o exemplo",
  lostBar: "O T3 Code parou de responder. Os cartões dele podem estar desatualizados.",
  expiredBar: "O T3 Code precisa da sua aprovação de novo.", details: "Detalhes",

  open: "Abrir", complete: "Marcar como feito", reopen: "Reabrir",
  openConversation: "Abrir conversa", conversation: "Conversa", openLink: "Abrir link", link: "Link", newTab: "abre em outra aba",
  reasonInput: "Esperando sua resposta", reasonFailed: "Parou com erro", reasonBackground: "Rodando em segundo plano",
  pull: "Pull request", pullOpen: "aberto", pullMerged: "mesclado", pullClosed: "fechado",
  step: "Agora",

  sayCreated: "Cartão novo: {title}", sayMoved: "{title} foi para {column}", sayDone: "Feito: {title}",
  saySentBack: "Voltou: {title}, agora em {column}", sayRemoved: "Cartão removido",

  close: "Fechar", card: "Cartão", editCard: "Editar cartão",
  fieldTitle: "Título", fieldNote: "Nota", fieldColumn: "Coluna", fieldProject: "Projeto", fieldLink: "Link",
  optional: "opcional", linkHint: "Começa com http:// ou https://",
  save: "Salvar", add: "Criar cartão", remove: "Apagar", removeAsk: "Apagar este cartão? Não dá para desfazer.", keep: "Manter",
  discardAsk: "Fechar sem salvar?", discard: "Descartar mudanças", keepEditing: "Continuar editando",
  needTitle: "Escreva um título.", badLink: "Use um endereço que comece com http:// ou https://.",
  changedElsewhere: "Este cartão mudou enquanto você editava. Seu texto continua aqui. Salve para mantê-lo.",
  goneElsewhere: "Este cartão foi removido.",
  mirror: "Este cartão espelha uma conversa do T3 Code. Para mudar, abra a conversa.",
  readOnly: "Este cartão não pode ser editado aqui.",
  onlyYou: "Só você resolve", waitingFor: "Esperando {name}", waitingWho: "Falta dizer quem", nextIs: "Próximo: {step}",
  dueOn: "Prazo {day}", dueToday: "Vence hoje", overdue: "Atrasado: {day}", inCharge: "Responsável: {name}", tagged: "Etiqueta: {tag}",
  draftNeeds: "Rascunho. Falta: {what}", forAgents: "Para um agente",

  whoFor: "Para quem é?", forMe: "Para mim", forMeHint: "Um lembrete, ou algo que você faz.", forAgent: "Para um agente", forAgentHint: "Trabalho que um agente pega na fila.",
  missingMark: "falta", readyMark: "pronto", exampleIs: "Por exemplo: {example}",
  stillMissing: "Ainda falta: {what}. Guarde como rascunho agora e termine depois. Nenhum agente pega antes disso.",
  allThere: "Está completo. Um agente pode pegar em A seguir.",
  addDraft: "Guardar rascunho", addQueue: "Pôr na fila", addedDraft: "Rascunho guardado. Ele fica em Com você até ficar completo.", addedQueue: "Está na fila.",
  textKept: "Seu texto está guardado. Novo cartão traz de volta.", textBack: "Isto é o que você estava escrevendo.", startOver: "Começar de novo",
  askContext: "Contexto", askContextLike: "Os clientes ligam para saber o horário. A página não mostra.",
  askDeliver: "O que entregar", askDeliverLike: "Uma página com o horário de funcionamento, com link no menu.",
  askCheck: "Como conferir", askCheckLike: "Abrir a página no celular: o horário dos sete dias está lá.",
  fieldNextStep: "Próximo passo", fieldWaitingFor: "Esperando quem", fieldWaitingForHint: "O nome da pessoa, ou do que ele espera.",
  fieldDue: "Prazo", fieldAssignee: "Responsável", fieldTags: "Etiquetas", fieldTagsHint: "Separadas por vírgula.",
  more: "Mais", about: "Sobre este cartão",

  spaceSettings: "Configurar o espaço", settingsAsk: "O que um cartão para agente precisa dizer",
  settingsAskHint: "Sem tudo isso, o cartão fica como rascunho e nenhum agente pega. Vale também para os cartões que já estão na fila.",
  askName: "Pergunta {n}", askLike: "Exemplo da pergunta {n}", askAdd: "Acrescentar pergunta", askRemove: "Tirar a pergunta {n}", askNeedsName: "Escreva a pergunta, ou tire-a.",
  settingsYou: "O que só você resolve", settingsYouHint: "Um cartão que ninguém começou, com esta etiqueta e com você como responsável, vai para Com você. Nenhum agente o pega na fila. Deixe os dois vazios para desligar.",
  fieldOwner: "Seu nome, como nos cartões", fieldPersonTag: "Etiqueta que pede uma pessoa", settingsHalf: "Preencha os dois, ou deixe os dois vazios.",
  errRefused: "Um destes valores não serve. Seu texto continua aqui.",

  agent: "Agente", model: "Modelo", state: "Estado", created: "Criado", updated: "Atualizado", finished: "Concluído",
  saved: "Salvo.", added: "Criado.", removed: "Apagado.", completed: "Feito: {title}", undo: "Desfazer",

  err0: "O Boardlings não está respondendo. Ele ainda está aberto?", err401: "Digite a chave de acesso de novo.",
  err403: "O Boardlings recusou este pedido.", err404: "Este cartão não existe mais.",
  err409: "Este cartão mudou ou não pode ser editado aqui.", err413: "O texto é longo demais.", err429: "Pedidos demais. Espere um momento.",
  err503: "O Boardlings está ocupado. Tente de novo.", errOther: "Não deu certo. Nada mudou.",
  openFailed: "O painel não abriu", retry: "Tentar de novo", staleBar: "Não deu para atualizar. O que está na tela pode estar velho.",

  t3Title: "T3 Code",
  t3Off: "Não conectado", t3Approve: "Esperando aprovação", t3On: "Conectado", t3Lost: "Sem resposta", t3Again: "Aprovação vencida",
  t3NotFoundHead: "O T3 Code não foi encontrado", t3NotFoundText: "Abra o T3 Code neste computador e procure de novo.",
  t3FoundHead: "O T3 Code está aberto", t3FoundText: "O T3 Code abre em outra aba e pede a sua aprovação. Escolha “Read only”.",
  t3ConnectingHead: "Aprove no T3 Code", t3ConnectingText: "Escolha “Read only” na aba do T3 Code. Esta página se atualiza sozinha.",
  t3ConnectedHead: "Conectado", t3ConnectedText: { one: "Mostrando {n} conversa.", other: "Mostrando {n} conversas." },
  t3LostHead: "O T3 Code não responde", t3LostText: "O Boardlings continua tentando. Se o T3 Code estiver fechado, abra-o.",
  t3ExpiredHead: "A aprovação venceu", t3ExpiredText: "Conecte de novo para manter o painel em dia.",
  t3Since: "Desde {when}", t3Address: "Endereço", t3AddressHint: "Se o T3 Code usa outro endereço neste computador, digite aqui.",
  t3AddressBad: "Use um endereço deste computador, como http://localhost:3773.",
  t3Look: "Procurar de novo", t3NoAnswer: "Nenhum T3 Code respondeu nesse endereço.",
  t3Example: "Este é o painel de exemplo. Para conectar o T3 Code, abra o Boardlings de novo sem “demo”.", t3OpenAgain: "Abrir a página de aprovação", t3Restart: "Começar de novo", t3ConnectAgain: "Conectar de novo",
  t3BadUrl: "O T3 Code deu um endereço fora deste computador, e por isso ele não foi aberto.",
  t3CodeHead: "Se o T3 Code pedir um código",
  t3Code1: "No T3 Code, abra Settings → Sharing & access e crie um código.", t3Code2: "Ou rode isto em um terminal:",
  t3Code3: "Digite o código na página do T3 Code. O Boardlings nunca pede esse código.",
  t3ReadsHead: "O que o Boardlings lê",
  t3Reads: ["Título, estado e datas", "Se espera sua resposta", "Projeto", "Agente e modelo", "Pull requests", "Link da conversa", "Quantas tarefas de fundo e subagentes ela tem"],
  t3NeverHead: "O que ele nunca lê", t3Never: ["Mensagens", "Código", "Arquivos", "Chaves"],
  t3Local: "O Boardlings não envia nada para fora.",
  t3LocalBut: "Um agente a quem você der uma chave pode ler este painel. Um aparelho com a sua chave de acesso também.",
  t3Disconnect: "Desconectar", t3DisconnectAsk: "Desconectar o T3 Code? Os cartões dele saem do painel. Os seus ficam.", t3Stay: "Continuar conectado",
  t3Gone: "Desconectado. A permissão foi removida do T3 Code.",
  t3GoneHalf: "Desconectado aqui. O T3 Code não respondeu, então remova o Boardlings lá também: Settings → Sharing & access.",
  t3Legal: "Funciona com o T3 Code. Sem vínculo com o T3 Code nem endosso dele.",

  enterTitle: "Digite a chave de acesso", enterText: "Este painel pede uma chave: só quem tem a chave pode abrir.",
  enterLabel: "Chave de acesso", enterHint: "Ela apareceu uma vez no terminal. Perdeu? Abra o Boardlings com --new-access-key.", enterGo: "Abrir o painel",
  enterEmpty: "Digite a chave.", enterWrong: "Essa chave não funcionou.", enterSlow: "Tentativas demais. Espere um minuto.",
};

export const languages = { en, pt };
export const lang = typeof navigator !== "undefined" && /^pt\b/i.test(navigator.language || "") ? "pt" : "en";
const table = languages[lang], locale = lang === "pt" ? "pt-BR" : "en";
const plurals = new Intl.PluralRules(locale);

/** The sentence for `key`, with {names} filled in. Plural sentences choose by `n`. */
export function t(key, values = {}) {
  let text = table[key];
  if (text == null) throw new Error("Missing sentence: " + key);
  if (Array.isArray(text)) return text;
  if (typeof text === "object") text = text[plurals.select(values.n)] || text.other;
  return text.replace(/\{(\w+)\}/g, (_, name) => String(values[name] ?? ""));
}

/** Fills the fixed parts of a page: data-t for text, data-t-label for aria-label and title, data-t-hint for placeholder. */
export function translate(root = document) {
  document.documentElement.lang = locale;
  for (const node of root.querySelectorAll("[data-t]")) node.textContent = t(node.dataset.t);
  for (const node of root.querySelectorAll("[data-t-label]")) { node.setAttribute("aria-label", t(node.dataset.tLabel)); if (node.tagName === "BUTTON") node.title = t(node.dataset.tLabel); }
  for (const node of root.querySelectorAll("[data-t-hint]")) node.placeholder = t(node.dataset.tHint);
}

/** A day written as 2027-01-31, without a clock: it is the same day in every time zone. */
export function day(iso) {
  const [year, month, date] = String(iso).split("-").map(Number), then = new Date(year, month - 1, date), near = year === new Date().getFullYear();
  return Number.isNaN(then.getTime()) ? "" : new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", ...(near ? {} : { year: "numeric" }) }).format(then);
}
export const list = (words) => new Intl.ListFormat(locale, { style: "long", type: "conjunction" }).format(words);
const relative = new Intl.RelativeTimeFormat(locale, { numeric: "auto", style: "narrow" });
const exact = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
export function ago(iso, now) {
  const seconds = (Date.parse(iso) - now) / 1000;
  if (Number.isNaN(seconds)) return "";
  const size = Math.abs(seconds);
  if (size < 45) return relative.format(0, "second");
  if (size < 3600) return relative.format(Math.round(seconds / 60), "minute");
  if (size < 86400) return relative.format(Math.round(seconds / 3600), "hour");
  return relative.format(Math.round(seconds / 86400), "day");
}
export const when = (iso) => { const date = new Date(iso); return Number.isNaN(date.getTime()) ? "" : exact.format(date); };
