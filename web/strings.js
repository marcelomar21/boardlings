// Every sentence the page shows. English by default, Portuguese when the browser asks for it.
const en = {
  skip: "Skip to the board",
  loading: "Opening the board…",
  columns: "Columns", board: "Board",
  colYou: "Needs you", colNext: "To do", colWorking: "Working", colWaiting: "Waiting", colReady: "Ready", colDone: "Shipped",
  emptyYou: "Nothing needs you.", emptyNext: "Nothing lined up.", emptyWorking: "No one is working right now.",
  emptyWaiting: "Nothing is waiting.", emptyReady: "Nothing to approve.", emptyDone: "Nothing shipped yet.", emptySearch: "No match here.",
  callsYou: { one: "{n} card here needs you", other: "{n} cards here need you" }, needsFiltered: "Only what needs you", sayNeeds: "Needs you: {title}",
  statsHead: "Right now", stat_shipped: "Shipped today", stat_working: "At work", stat_ready: "To approve", stat_you: "Needs you",
  percent: "{n}%", progressOf: "{n}% done", workingFor: "Working for {time}", justStarted: "Just started",
  finishedAt: "Finished {when}", pullsMerged: { one: "{n} pull request merged", other: "{n} pull requests merged" }, pullsLeft: { one: "{n} more pull request", other: "{n} more pull requests" },
  approve: "Approve", approveAll: "Approve {n}", approveAllOf: { one: "Approve the {n} card that is ready", other: "Approve the {n} cards that are ready" },
  approved: { one: "{n} card approved. It is in Shipped.", other: "{n} cards approved. They are in Shipped." }, approvedBack: { one: "It is back in Ready.", other: "They are back in Ready." },
  crewAsks: "Asks you", crewFailed: "Error", fieldResult: "Result", fieldProgress: "Progress",
  crewCalls: { one: "{n} needs you", other: "{n} need you" }, crewSum: "{n} of {of} at work", crewMore: { one: "{n} more further on", other: "{n} more further on" },
  readyRefuses: "Only finished work lands here.", mirrorRefuses: "This conversation only moves in T3 Code.",
  laneMark: "{lane} · {mark}", approvedOn: "Approved",
  readyText: "Finished, and waiting for you to look. Approving sends it to Shipped.",
  pulseHead: "Last 24 hours", pulseKeyShipped: "shipped", pulseKeyWorking: "at work", pulseNone: "No record of these hours yet.", pulseFailed: "These hours could not be read. Trying again.", pulseGap: "no record", pulseNow: "now", pulseHour: "Hour",
  pulseSpan: "{from} to {to}", pulseShipped: { one: "{n} shipped", other: "{n} shipped" }, pulseWorking: { one: "{n} at work", other: "{n} at work" },
  pulseSum: "Last 24 hours: {shipped} shipped, up to {working} at work at once. The arrow keys read each hour.",
  showMore: "Show {n} more", seeAll: "See all ({n})",
  count: { one: "{n} card", other: "{n} cards" },

  agents: "Crew", agentsNone: "No live agents.", agentFilter: "{name}, {state}. Show only this agent's cards.",
  agentFiltered: "Only cards by {name}", showAll: "Show all",
  conversationFilter: "{name}, {state}. Show only this conversation.", conversationFiltered: "Only this conversation: {name}",
  stateWorking: "Working", stateWaiting: "Waiting", stateIdle: "Idle", stateAway: "Away",

  resting: "Resting", restingOpen: { one: "Resting, {n} conversation", other: "Resting, {n} conversations" }, restingFound: { one: "{n} conversation found in Resting", other: "{n} conversations found in Resting" }, restingSee: "See it there",
  restingSearch: "Search what is resting", restingHint: "Conversations that stopped and that nobody closed. One leaves when it goes back to work, or when you settle or archive it in T3 Code.",
  restingAll: { one: "{n} conversation in here", other: "{n} conversations in here" }, restingSome: "{n} of {total} in here", stopped: "Stopped", stoppedOn: "stopped {when}",

  spaces: "Spaces", everything: "Everything", spaceMain: "Main", fieldSpace: "Space",
  spaceNeeds: { one: "{name}, {n} card needs you", other: "{name}, {n} cards need you" },
  spaceGone: "This space was deleted.", spaceBroken: "The space {name} did not open. Its cards are not here.",
  placesHead: "Where each project goes", placesHint: "A new project goes to {name}.", placesOne: "Projects", placeIn: "On the board", placeOut: "Left out",
  leaveHead: "What stays off the board", leaveHint: "These conversations get no card, and Boardlings stores nothing about them. You can choose before you connect.",
  fieldLeaveTitles: "Conversations whose title begins with", fieldLeaveTitlesHint: "One beginning in each line. Capitals and accents make no difference.",
  leaveLive: "Show only what is going on", leaveLiveHint: "What works, waits or asks for something. What stopped or was settled stays out, also of Resting.",
  leaveNow: { one: "{n} conversation is left out now.", other: "{n} conversations are left out now." }, errLeaveTitles: "Write up to 50 lines, each of up to 100 characters.",

  machines: "Machines", machine: "Machine", machineHere: "This computer", machineBoard: "Computer of Boardlings", machineOwn: "Computer of T3 Code", machineUnnamed: "Machine without a name",
  machineLost: "No contact", machineLostSince: "No contact since {when}", machineExpired: "The link expired. Approve it again in T3 Code.",
  machinesLeftOut: { one: "{n} more machine is linked in T3 Code. Boardlings reads up to 16.", other: "{n} more machines are linked in T3 Code. Boardlings reads up to 16." },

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

  sayCreated: "New card: {title}", sayMoved: "{title} moved to {column}", sayDone: "Shipped: {title}",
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
  mirrorLost: "This card mirrors a conversation on a machine that stopped answering. It shows what was there the last time.",
  readOnly: "This card cannot be edited here.",
  onlyYou: "Only you can settle this", onlyThem: "Only {name} can settle this", errOnlyYou: "Only the person this space belongs to can settle this card.", waitingFor: "Waiting for {name}", waitingWho: "Say who it is waiting for", nextIs: "Next: {step}",
  dueOn: "Due {day}", dueToday: "Due today", overdue: "Overdue: {day}", inCharge: "In charge: {name}", tagged: "Tag: {tag}", tagsLeft: { one: "{n} more tag: {tags}", other: "{n} more tags: {tags}" },
  draftNeeds: "Draft. Missing: {what}", forAgents: "For an agent",

  whoFor: "Who is it for?", forMe: "For me", forMeHint: "A reminder, or something you do.", forAgent: "For an agent", forAgentHint: "Work that an agent picks up from the queue.",
  missingMark: "missing", readyMark: "ready", exampleIs: "For example: {example}",
  stillMissing: "Still missing: {what}. Save it as a draft now and finish later. No agent takes it until then.",
  allThere: "It is complete. An agent can take it from To do.",
  addDraft: "Save as a draft", addQueue: "Add to the queue", addedDraft: "Draft saved. It is marked Needs you until it is complete.", addedQueue: "Added to the queue.",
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
  settingsYou: "What only you can settle", settingsYouHint: "A card that nobody has started, with this tag and with you in charge, is marked Needs you. No agent takes it from the queue. Leave both empty to turn it off.",
  fieldOwner: "Your name, as on the cards", fieldPersonTag: "Tag that asks for a person", settingsHalf: "Fill in both, or leave both empty.",
  settingsTags: "Tags on the board", settingsTagsHint: "A closed card shows up to two tags, and how many more it has. The ones you write here do not show there. They stay in the open card, in the archive and in the search.",
  fieldHiddenTags: "Tags to leave out", fieldHiddenTagsHint: "With a comma between them. An asterisk at the end takes all that begin the same way: size-* also takes size-a4.",
  errHidden: "A space leaves out up to 30 tags, each of up to 30 characters.",
  errRefused: "The questions of this space changed. Your text is still here: try again.", errSameAsk: "Two questions have the same name.", errTags: "A card has up to 10 tags, each of up to 30 characters.",

  comments: "Comments", commentsNone: "No comments yet.", commentCount: { one: "{n} comment", other: "{n} comments" }, fieldComment: "Write a comment", commentAdd: "Comment", needComment: "Write the comment.",
  commentRemove: "Delete the comment by {name}", commentRemoveAsk: "Delete this comment? It cannot be undone.", byYou: "You", bySomeone: "Someone", provedBy: "Proof given by", archivedBy: "Put away by", byBoard: "The board", errComments: "A card has up to 500 comments.",
  sayComment: "{name} commented on {title}",
  history: "History", historyNone: "Nothing changed since the board started to keep a history.", whatCreated: "Created the card.", whatArchived: "Put it in the archive.", whatUnarchived: "Brought it back from the archive.",
  changeFrom: "{field}: from {from} to {to}", changeTo: "{field}: {to}", changeGone: "{field}: removed. It was {from}",
  fieldProof: "Proof", fieldProofHint: "A link, or a sentence that says how it was checked.", needProof: "This space asks for proof: a link, or a sentence that says how it was checked.",
  finishCard: "Finish the card", finishedElsewhere: "Someone else already finished this card. Your text was not saved and is still here: copy it if you need it.", openProof: "Open the proof", proofIs: "Proof: {proof}",
  settingsDone: "When a card is done", settingsProof: "Ask for proof", settingsProofHint: "A link, or a sentence that says how it was checked. You and the agents have to give it. Cards that are already done stay as they are.",
  archive: "Archive", archiveIt: "Put in the archive", archivedNow: "It is in the archive.", archivedOn: "archived {when}", bringBack: "Bring back", broughtBack: "It is back in Shipped.",
  archiveSearch: "Search the archive", archiveEmpty: "The archive is empty. A card that is done can be put here, out of the way.", archiveFound: { one: "{n} card in here", other: "{n} cards in here" }, archiveHas: { one: "{n} card found in the archive", other: "{n} cards found in the archive" },
  archiveAll: "Archive everything done", archiveAllAsk: { one: "Put the {n} card that is done in the archive?", other: "Put the {n} cards that are done in the archive?" }, archivedMany: { one: "{n} card went to the archive.", other: "{n} cards went to the archive." }, notNow: "Not now",
  saveFirst: "Save what you changed first.", awayElsewhere: "This card went to the archive. Bring it back to change it.", errArchiveFull: "The archive is full. Delete some of its cards first.",
  sayArchived: "Archived: {title}", sayBrought: "Back from the archive: {title}",

  doors: "Doors for errors", doorsOf: "Doors for errors: {name}", doorsHint: "A program that watches for errors can leave them here as cards.", doorsOpen: "See the doors",
  doorsText: "A program sends an error with the password of its door, and it becomes a card. The same error again adds to the card that is there.", doorsNever: "A door reads nothing and changes nothing else.",
  doorsHere: "Doors of this space", doorsNone: "No doors yet.", doorTakes: "up to {n} an hour", doorSince: "since {when}", doorRevoke: "Revoke", doorRevokeName: "Revoke the door {name}", doorRevokeAsk: "Revoke the door {name}? Its password stops working. Its cards stay.",
  doorAdd: "New door", doorName: "Name", doorNameHint: "The name of the program. It shows on the cards.", doorLimit: "Errors it can send in an hour", doorLimitHint: "The board says so when more than this arrive.", doorAgain: "When the error comes back after the card is done", doorReopen: "reopens the card", doorNew: "makes another card",
  doorMake: "Create door", doorMade: "The door {name} is ready", doorOnce: "Copy the password now. It is not shown again.", doorPassword: "Password", doorTry: "To try it in a terminal", doorSample: "Checkout: the payment took too long", copy: "Copy", copied: "Copied.", copyByHand: "It is selected: copy it with the keyboard.",
  doorNameRule: "Use letters, numbers, dots, dashes or underscores, starting with a letter or a number.", doorLimitRule: "Use a number from 1 to 1,000.", doorTaken: "There is already a door with this name.", doorsFull: "The board has 50 doors. Revoke one first.", doorGone: "This door no longer exists.",
  door: "Door", doorCount: "Times", doorFirst: "First time", doorLast: "Last time", doorRemoved: "Private pieces removed", doorCame: "Came through the door", doorTimes: { one: "{n} time", other: "{n} times" }, byDoor: "Door {name}",
  doorText: "A program sent this through the door {name}. Nobody checked the text.",
  leftLimit: { one: "{n} error from the door {name} was left out since {when}: it passed {most} an hour.", other: "{n} errors from the door {name} were left out since {when}: it passed {most} an hour." },
  leftFull: { one: "{n} error from the door {name} was left out since {when}. The last one found the board full.", other: "{n} errors from the door {name} were left out since {when}. The last one found the board full." },
  leftMany: { one: "{n} error from the door {name} was left out since {when}. Doors have as many cards here as they may: archive or delete some.", other: "{n} errors from the door {name} were left out since {when}. Doors have as many cards here as they may: archive or delete some." },
  leftBusy: { one: "{n} error from the door {name} was lost since {when}: it did not finish arriving, or came with too many others.", other: "{n} errors from the door {name} were lost since {when}. The last one did not finish arriving, or came with too many others." }, leftSeen: "Got it", sayLeft: "Errors from the door {name} are being left out",

  agent: "Agent", model: "Model", state: "State", created: "Created", createdBy: "Created by", updated: "Updated", updatedBy: "Updated by", finished: "Finished",
  saved: "Saved.", added: "Added.", removed: "Deleted.", completed: "Shipped: {title}", undo: "Undo",

  err0: "Boardlings is not answering. Is it still running?", err401: "Enter the access key again.",
  err403: "Boardlings refused this request.", err404: "This card no longer exists.",
  err409: "This card changed or cannot be edited here.", err413: "That is too long.", err429: "Too many requests. Wait a moment.",
  err503: "Boardlings is busy. Try again.", errOther: "That did not work. Nothing was changed.",
  openFailed: "The board did not open", retry: "Try again", staleBar: "Could not refresh. What you see may be out of date.",

  t3Title: "T3 Code",
  t3Off: "Not connected", t3Approve: "Waiting for approval", t3On: "Connected", t3Lost: "Not answering", t3Again: "Approval expired",
  t3NotFoundHead: "T3 Code was not found", t3NotFoundText: "Open T3 Code on this computer, or type the address of one that runs somewhere else.",
  t3FoundHead: "T3 Code is running", t3FoundText: "T3 Code opens in a new tab and asks for your approval. Right before you approve, check that “Read only” is still chosen.",
  t3ConnectingHead: "Approve in T3 Code", t3ConnectingText: "In the T3 Code tab, type the code if it asks for one. Right before you approve, check that “Read only” is still chosen. This page updates by itself.",
  t3ConnectedHead: "Connected", t3ConnectedText: { one: "Showing {n} conversation.", other: "Showing {n} conversations." },
  t3LostHead: "T3 Code is not answering", t3LostText: "Boardlings keeps trying. If T3 Code is closed, open it.",
  t3ExpiredHead: "The approval expired", t3ExpiredText: "Connect again to keep the board up to date.",
  t3Since: "Since {when}", t3Address: "Address", t3AddressHint: "T3 Code shows it under Settings → Sharing & access.",
  t3AddressBad: "Use the address T3 Code shows. It starts with https://, or with http://localhost on this computer.",
  t3AddressPlain: "http only works for a T3 Code on this computer. For another one, use its https address: without it, the access would travel unprotected.",
  t3Elsewhere: "Use another address", t3Go: "Look there", t3Move: "Change the address",
  t3MoveAsk: "Change to {new}? Boardlings first gives back the access to {old}. The conversations leave this board until you approve the new address. Your own cards stay.",
  t3OldLeft: "Boardlings could not give back the access to {old}. Remove it there: Settings → Sharing & access.",
  t3ApproveThere: "Finish this on the computer where Boardlings runs: the approval comes back to it.",
  t3Look: "Look again", t3NoAnswer: "No T3 Code answered at this address.",
  t3Example: "This is the example board. To connect T3 Code, start Boardlings again without “demo”.", t3OpenAgain: "Open the approval page", t3Restart: "Start again", t3ConnectAgain: "Connect again",
  t3Blocked: "Your browser did not open the T3 Code tab. Open it with the button below.",
  t3BadUrl: "T3 Code gave an address that is not safe, so it was not opened.",
  t3CodeHead: "If T3 Code asks for a code",
  t3Code1: "In T3 Code, open Settings → Sharing & access and create a code.", t3Code2: "Or run this in a terminal:",
  t3Code3: "Type the code on the T3 Code page. Then check “Read only” again: the choice can change after the code. Boardlings never asks for the code.",
  t3ReadsHead: "What Boardlings reads",
  t3Reads: ["Title, state and dates", "Whether it waits for your answer", "Project", "Agent and model", "Pull requests", "Link to the conversation", "How many background tasks and subagents it has", "The same from the machines linked in T3 Code, and their names"],
  t3NeverHead: "What it never reads", t3Never: ["Messages", "Code", "Files", "Keys"],
  t3Local: "Boardlings sends nothing out. It only asks T3 Code, at its address.",
  t3LocalBut: "An agent you give a key to can read this board. So can a device with your access key.",
  t3Disconnect: "Disconnect", t3DisconnectAsk: "Disconnect T3 Code? Its cards leave this board. Your own cards stay.", t3Stay: "Stay connected",
  t3Gone: "Disconnected. The permission was removed from T3 Code.",
  t3GoneHalf: "Disconnected here. T3 Code did not answer, so remove Boardlings there too: Settings → Sharing & access.",
  t3Legal: "Works with T3 Code. Not affiliated with or endorsed by T3 Code.",

  inTitle: "Sign in", inText: "This board opens for the people on its list.", inGo: "Continue with your account", inKey: "Use the access key",
  inWelcome: "Welcome", inNot: "You are not in", inOpen: "Open the board", inAgain: "Try again",
  // How a sign-in ended: "in_" and the code in src/said.rs.
  in_welcome: "You are in. The board opens by itself.",
  in_old_link: "This sign-in was started in another browser, or more than ten minutes ago. Start again.",
  in_denied: "The sign-in was not completed at your account.",
  in_silent: "The service that checks accounts is not answering. Try again in a moment.",
  in_refused: "The answer about your account could not be confirmed, so nobody was let in. Try again. If it goes on, tell an owner of this board.",
  in_unverified: "Your account did not say that this email address is verified. Verify it there, then try again.",
  in_not_listed: "This account is not on the list of this board. Ask an owner to add your email address, or use another account.",
  in_other_account: "This email address already came in with another account of your provider, so nobody was let in. If you changed accounts, ask an owner of this board to unlink the old one.",
  in_crowded: "Too many people are signing in at once. Wait a moment and try again.",
  in_failed: "Something went wrong. Try again.",

  enterTitle: "Enter the access key", enterText: "This board asks for a key, so that only people who have it can open it.",
  enterLabel: "Access key", enterHint: "It was shown once in the terminal. Lost it? Start Boardlings with --new-access-key.", enterGo: "Open the board",
  enterEmpty: "Type the key.", enterWrong: "That key did not work.", enterSlow: "Too many tries. Wait a minute.",

  signOutAll: "Sign out of all devices", spaceClosed: "This space is not open to you any more.", noSpaceBar: "No space of this board is open to you now. Ask an owner.",
  people: "People", peopleHint: "An owner opens everything and changes this list. A guest opens only the spaces you choose, and does not know that there are others.",
  peopleOwner: "Owner. Opens everything.", peopleGuest: "Guest. Opens: {names}", peopleGuestT3: "Guest. Opens: {names}, with the T3 Code cards", peopleNothing: "nothing", peopleYou: "You",
  peopleSettles: "Also finishes the cards that only one person settles in {names}: the name written there is theirs.",
  peopleNew: "Add a person", peopleAdd: "Add", peopleAdded: "Added. They can sign in now.", peopleChange: "Change", peopleRemove: "Remove", peopleGone: "Removed, and signed out of every device.",
  peopleRemoveAsk: "Remove {email}? Their open boards close at once.", peopleRemoveMe: "Remove yourself, {email}? This board closes for you at once.",
  peopleName: "On cards: {name}",
  peopleRelease: "Unlink account", peopleReleased: "Unlinked, and signed out of every device.",
  peopleReleaseAsk: "Unlink the account of {email}? They are signed out, and the next account that comes in with this address is the one that stays.",
  peopleReleaseMe: "Unlink your own account, {email}? You are signed out, and the next account that comes in with this address is the one that stays.",
  peopleSpaces: "Spaces this person opens", peopleT3: "Also show the T3 Code cards of these spaces", peopleFull: "The list is full. Remove somebody first.",
  email: "Email address", role: "Role", roleGuest: "Guest", roleOwner: "Owner", roleLeft: "No longer here", cancel: "Cancel",
  badEmail: "Type a whole email address, such as ana@example.com.", needSpace: "Choose at least one space.", lastOwner: "This is the last owner. Make somebody else an owner first.",

  untitled: "Untitled", stepFinished: "Finished: {title}", stepFinishedDoor: "Finished a card from the door {name}", stepSilent: "No signal for 20 minutes",

  errT3Connected: "T3 Code is already connected.", errT3Many: "Too many sign-ins are waiting. Finish one or wait ten minutes.",
  errT3Missing: "T3 Code was not found. Open it and look again.", errT3Refused: "T3 Code did not accept the connection request. Try again.",
  errFull: "The board is full. Archive or delete some cards first.", errTooLong: "Too long. A title has up to 200 characters, a note 4,000, a project 80 and a link 2,000.",

  // Notices about the T3 Code connection: "t3_" and the code in src/said.rs.
  t3_stranger: "Another user of this computer answers at the address of T3 Code. Boardlings sent nothing there.",
  t3_unproven: "Boardlings could not confirm in time that T3 Code runs as your user, so it sent nothing there. T3 Code may be busy, or another user of this computer may be using its address.",
  t3_untrusted: "The certificate of this address is expired, belongs to another name, or is not trusted by the computer of Boardlings. Boardlings sent nothing there.",
  t3_other_issuer: "The answer did not come from the T3 Code you connected. Try again.",
  t3_denied: "The connection was not approved in T3 Code.",
  t3_unfinished: "T3 Code did not finish the sign-in. Try again.",
  t3_not_read_only: "The approval gave more than Read only, so Boardlings refused it and gave the access back. Connect again. Right before you approve, check that “Read only” is still chosen: it can change after you type a code.",
  t3_not_read_only_left: "The approval gave more than Read only, so Boardlings refused it. Connect again. Right before you approve, check that “Read only” is still chosen: it can change after you type a code. The refused access is still open: revoke it in T3 Code, under Settings, Sharing & access.",
  t3_not_kept: "Boardlings could not keep this connection. Boardlings gave the access back.",
  t3_not_kept_left: "Boardlings could not keep this connection. Revoke it in T3 Code, under Settings, Sharing & access.",
  t3_too_slow: "The approval took more than ten minutes. Try again.",
  t3_revoke_there: "T3 Code could not be reached. Revoke Boardlings there, under Settings, Sharing & access.",
  t3_ended: "T3 Code ended this connection. Connect again to keep watching.",
  t3_ended_left: "T3 Code ended this connection. Connect again to keep watching. If Boardlings is still listed in T3 Code, revoke it there, under Settings, Sharing & access.",
  t3_silent: "T3 Code is not answering. Boardlings keeps trying.",
  t3_strange: "T3 Code answered in a way Boardlings does not understand. One of them may need an update.",
  t3_done: "T3 Code is connected. You can close this tab and go back to the board.",
  t3_old_link: "This sign-in link is not valid any more. Start again from the board.",
  t3_failed: "Something went wrong. Start again from the board.",

  // The example, word for word as in src/demo.rs. `example` finds a sentence here and answers with the one in the same place.
  example: [
    "Pick the welcome message for new accounts", "Two versions are ready. One is short, one shows an example.",
    "Add a dark theme to the settings page", "Follow the system setting by default.",
    "Fix the checkout test that fails on Mondays", "It compares dates in two time zones.",
    "Make search ignore accents", "Typing \"cafe\" should also find \"café\".",
    "Update the image library", "Waiting for the full test run.",
    "Export invoices as CSV", "Shrink the home page images", "Write the release notes for version 2.4", "Remove the old login screen", "Show the delivery date on the order page",
    "The short one, or the one with an example?", "Reproducing the failure", "Reading the search index", "Comparing the two time zones", "Waiting on the test run",
    "Listing the colors in use", "Running the test 200 times", "Drawing the dark palette", "Reading the invoice format", "Tests passed, updating the lock file",
    "Should \"ß\" match \"ss\"?", "Using the short one", "Measuring the page", "Adding the last rule", "Converting 14 images",
    "The export stopped: disk full", "Reading what was merged", "Trying again with a smaller batch", "Writing the summary",
  ],
};

const pt = {
  skip: "Ir para o painel",
  loading: "Abrindo o painel…",
  columns: "Colunas", board: "Painel",
  colYou: "Precisa de você", colNext: "A fazer", colWorking: "Fazendo", colWaiting: "Esperando", colReady: "Pronto", colDone: "Entregue",
  emptyYou: "Nada depende de você.", emptyNext: "Nada na fila.", emptyWorking: "Ninguém trabalhando agora.",
  emptyWaiting: "Nada esperando.", emptyReady: "Nada para aprovar.", emptyDone: "Nada entregue ainda.", emptySearch: "Nada encontrado aqui.",
  callsYou: { one: "{n} cartão aqui precisa de você", other: "{n} cartões aqui precisam de você" }, needsFiltered: "Só o que precisa de você", sayNeeds: "Precisa de você: {title}",
  statsHead: "Agora", stat_shipped: "Entregues hoje", stat_working: "Ativos", stat_ready: "Para aprovar", stat_you: "Precisa de você",
  percent: "{n}%", progressOf: "{n}% feito", workingFor: "Trabalhando há {time}", justStarted: "Começou agora",
  finishedAt: "Terminou {when}", pullsMerged: { one: "{n} pull request mesclado", other: "{n} pull requests mesclados" }, pullsLeft: { one: "mais {n} pull request", other: "mais {n} pull requests" },
  approve: "Aprovar", approveAll: "Aprovar {n}", approveAllOf: { one: "Aprovar o {n} cartão que está pronto", other: "Aprovar os {n} cartões que estão prontos" },
  approved: { one: "{n} cartão aprovado. Está em Entregue.", other: "{n} cartões aprovados. Estão em Entregue." }, approvedBack: { one: "Voltou para Pronto.", other: "Voltaram para Pronto." },
  crewAsks: "Pergunta", crewFailed: "Erro", fieldResult: "Resultado", fieldProgress: "Progresso",
  crewCalls: { one: "{n} precisa de você", other: "{n} precisam de você" }, crewSum: "{n} de {of} ativos", crewMore: { one: "mais {n} adiante", other: "mais {n} adiante" },
  readyRefuses: "Só entra aqui o que ficou pronto.", mirrorRefuses: "Esta conversa só muda de lugar no T3 Code.",
  laneMark: "{lane} · {mark}", approvedOn: "Aprovado em",
  readyText: "Terminou e espera você olhar. Aprovar manda para Entregue.",
  pulseHead: "Últimas 24 horas", pulseKeyShipped: "entregues", pulseKeyWorking: "ativos", pulseNone: "Ainda sem registro destas horas.", pulseFailed: "Não deu para ler estas horas. Tentando de novo.", pulseGap: "sem registro", pulseNow: "agora", pulseHour: "Hora",
  pulseSpan: "{from} às {to}", pulseShipped: { one: "{n} entregue", other: "{n} entregues" }, pulseWorking: { one: "{n} ativo", other: "{n} ativos" },
  pulseSum: "Últimas 24 horas: {shipped} entregues, até {working} ativos ao mesmo tempo. As setas leem cada hora.",
  showMore: "Mostrar mais {n}", seeAll: "Ver todas ({n})",
  count: { one: "{n} cartão", other: "{n} cartões" },

  agents: "Equipe", agentsNone: "Nenhum agente ativo.", agentFilter: "{name}, {state}. Mostrar só os cartões deste agente.",
  agentFiltered: "Só os cartões de {name}", showAll: "Mostrar todos",
  conversationFilter: "{name}, {state}. Mostrar só esta conversa.", conversationFiltered: "Só esta conversa: {name}",
  stateWorking: "Trabalhando", stateWaiting: "Esperando", stateIdle: "Livre", stateAway: "Fora",

  resting: "Paradas", restingOpen: { one: "Paradas, {n} conversa", other: "Paradas, {n} conversas" }, restingFound: { one: "{n} conversa encontrada em Paradas", other: "{n} conversas encontradas em Paradas" }, restingSee: "Ver lá",
  restingSearch: "Buscar nas paradas", restingHint: "Conversas que pararam e que ninguém encerrou. Uma sai daqui quando volta a trabalhar ou quando você a encerra (Settle) ou arquiva no T3 Code.",
  restingAll: { one: "{n} conversa aqui", other: "{n} conversas aqui" }, restingSome: "{n} de {total} aqui", stopped: "Parou", stoppedOn: "parou em {when}",

  spaces: "Espaços", everything: "Tudo", spaceMain: "Principal", fieldSpace: "Espaço",
  spaceNeeds: { one: "{name}, {n} cartão com você", other: "{name}, {n} cartões com você" },
  spaceGone: "Este espaço foi apagado.", spaceBroken: "O espaço {name} não abriu. Os cartões dele não estão aqui.",
  placesHead: "Para onde vai cada projeto", placesHint: "Um projeto novo vai para {name}.", placesOne: "Projetos", placeIn: "No painel", placeOut: "Fora do painel",
  leaveHead: "O que fica fora do painel", leaveHint: "Estas conversas não viram cartão, e o Boardlings não guarda nada sobre elas. Dá para escolher antes de conectar.",
  fieldLeaveTitles: "Conversas com título que começa com", fieldLeaveTitlesHint: "Um começo em cada linha. Maiúsculas e acentos não fazem diferença.",
  leaveLive: "Mostrar só o que está em andamento", leaveLiveHint: "O que trabalha, espera ou pede algo. O que parou ou foi encerrado fica fora, também de Paradas.",
  leaveNow: { one: "{n} conversa está fora agora.", other: "{n} conversas estão fora agora." }, errLeaveTitles: "Escreva até 50 linhas, cada uma com até 100 letras.",

  machines: "Máquinas", machine: "Máquina", machineHere: "Este computador", machineBoard: "Computador do Boardlings", machineOwn: "Computador do T3 Code", machineUnnamed: "Máquina sem nome",
  machineLost: "Sem contato", machineLostSince: "Sem contato desde {when}", machineExpired: "A ligação venceu. Aprove de novo no T3 Code.",
  machinesLeftOut: { one: "Há mais {n} máquina ligada no T3 Code. O Boardlings lê até 16.", other: "Há mais {n} máquinas ligadas no T3 Code. O Boardlings lê até 16." },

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

  sayCreated: "Cartão novo: {title}", sayMoved: "{title} foi para {column}", sayDone: "Entregue: {title}",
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
  mirrorLost: "Este cartão espelha uma conversa de uma máquina que parou de responder. Ele mostra o que havia da última vez.",
  readOnly: "Este cartão não pode ser editado aqui.",
  onlyYou: "Só você resolve", onlyThem: "Só {name} resolve", errOnlyYou: "Só a pessoa a quem este espaço pertence resolve este cartão.", waitingFor: "Esperando {name}", waitingWho: "Falta dizer quem", nextIs: "Próximo: {step}",
  dueOn: "Prazo {day}", dueToday: "Vence hoje", overdue: "Atrasado: {day}", inCharge: "Responsável: {name}", tagged: "Etiqueta: {tag}", tagsLeft: { one: "Mais {n} etiqueta: {tags}", other: "Mais {n} etiquetas: {tags}" },
  draftNeeds: "Rascunho. Falta: {what}", forAgents: "Para um agente",

  whoFor: "Para quem é?", forMe: "Para mim", forMeHint: "Um lembrete, ou algo que você faz.", forAgent: "Para um agente", forAgentHint: "Trabalho que um agente pega na fila.",
  missingMark: "falta", readyMark: "pronto", exampleIs: "Por exemplo: {example}",
  stillMissing: "Ainda falta: {what}. Guarde como rascunho agora e termine depois. Nenhum agente pega antes disso.",
  allThere: "Está completo. Um agente pode pegar em A fazer.",
  addDraft: "Guardar rascunho", addQueue: "Pôr na fila", addedDraft: "Rascunho guardado. Ele fica marcado como Precisa de você até ficar completo.", addedQueue: "Está na fila.",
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
  settingsYou: "O que só você resolve", settingsYouHint: "Um cartão que ninguém começou, com esta etiqueta e com você como responsável, fica marcado como Precisa de você. Nenhum agente o pega na fila. Deixe os dois vazios para desligar.",
  fieldOwner: "Seu nome, como nos cartões", fieldPersonTag: "Etiqueta que pede uma pessoa", settingsHalf: "Preencha os dois, ou deixe os dois vazios.",
  settingsTags: "Etiquetas no painel", settingsTagsHint: "Um cartão fechado mostra até duas etiquetas e quantas mais ele tem. As que você escrever aqui não aparecem ali. Elas continuam no cartão aberto, no arquivo e na busca.",
  fieldHiddenTags: "Etiquetas que não aparecem", fieldHiddenTagsHint: "Separadas por vírgula. Um asterisco no fim vale para todas que começam igual: tamanho-* inclui tamanho-a4.",
  errHidden: "Um espaço esconde até 30 etiquetas, cada uma com até 30 letras.",
  errRefused: "As perguntas deste espaço mudaram. Seu texto continua aqui: tente de novo.", errSameAsk: "Duas perguntas têm o mesmo nome.", errTags: "Um cartão tem até 10 etiquetas, cada uma com até 30 letras.",

  comments: "Comentários", commentsNone: "Nenhum comentário ainda.", commentCount: { one: "{n} comentário", other: "{n} comentários" }, fieldComment: "Escrever um comentário", commentAdd: "Comentar", needComment: "Escreva o comentário.",
  commentRemove: "Apagar o comentário de {name}", commentRemoveAsk: "Apagar este comentário? Não dá para desfazer.", byYou: "Você", bySomeone: "Alguém", provedBy: "Prova dada por", archivedBy: "Guardado por", byBoard: "O painel", errComments: "Um cartão tem até 500 comentários.",
  sayComment: "{name} comentou em {title}",
  history: "Histórico", historyNone: "Nada mudou desde que o painel passou a guardar o histórico.", whatCreated: "Criou o cartão.", whatArchived: "Guardou no arquivo.", whatUnarchived: "Trouxe de volta do arquivo.",
  changeFrom: "{field}: de {from} para {to}", changeTo: "{field}: {to}", changeGone: "{field}: retirado. Era {from}",
  fieldProof: "Prova", fieldProofHint: "Um link, ou uma frase que diga como foi conferido.", needProof: "Este espaço pede uma prova: um link, ou uma frase que diga como foi conferido.",
  finishCard: "Concluir o cartão", finishedElsewhere: "Outra pessoa ou agente já concluiu este cartão. Seu texto não foi salvo e continua aqui: copie se precisar dele.", openProof: "Abrir a prova", proofIs: "Prova: {proof}",
  settingsDone: "Quando um cartão fica pronto", settingsProof: "Pedir uma prova", settingsProofHint: "Um link, ou uma frase que diga como foi conferido. Você e os agentes precisam dar. Os cartões que já estão feitos ficam como estão.",
  archive: "Arquivo", archiveIt: "Guardar no arquivo", archivedNow: "Está no arquivo.", archivedOn: "guardado em {when}", bringBack: "Trazer de volta", broughtBack: "Voltou para Entregue.",
  archiveSearch: "Buscar no arquivo", archiveEmpty: "O arquivo está vazio. Um cartão feito pode ser guardado aqui, fora do caminho.", archiveFound: { one: "{n} cartão aqui", other: "{n} cartões aqui" }, archiveHas: { one: "{n} cartão encontrado no arquivo", other: "{n} cartões encontrados no arquivo" },
  archiveAll: "Guardar tudo que está feito", archiveAllAsk: { one: "Guardar no arquivo o {n} cartão que está feito?", other: "Guardar no arquivo os {n} cartões que estão feitos?" }, archivedMany: { one: "{n} cartão foi para o arquivo.", other: "{n} cartões foram para o arquivo." }, notNow: "Agora não",
  saveFirst: "Salve antes o que você mudou.", awayElsewhere: "Este cartão foi para o arquivo. Traga-o de volta para mudar.", errArchiveFull: "O arquivo está cheio. Apague alguns cartões dele primeiro.",
  sayArchived: "Guardado no arquivo: {title}", sayBrought: "De volta do arquivo: {title}",

  doors: "Portas para erros", doorsOf: "Portas para erros: {name}", doorsHint: "Um programa que vigia erros pode deixá-los aqui como cartões.", doorsOpen: "Ver as portas",
  doorsText: "Um programa envia um erro com a senha da porta dele, e o erro vira um cartão. O mesmo erro de novo soma no cartão que já existe.", doorsNever: "Uma porta não lê nada e não muda mais nada.",
  doorsHere: "Portas deste espaço", doorsNone: "Nenhuma porta ainda.", doorTakes: "até {n} por hora", doorSince: "desde {when}", doorRevoke: "Revogar", doorRevokeName: "Revogar a porta {name}", doorRevokeAsk: "Revogar a porta {name}? A senha dela para de funcionar. Os cartões ficam.",
  doorAdd: "Nova porta", doorName: "Nome", doorNameHint: "O nome do programa. Ele aparece nos cartões.", doorLimit: "Erros que ela pode enviar em uma hora", doorLimitHint: "O painel avisa quando chegam mais do que isso.", doorAgain: "Quando o erro volta depois do cartão feito", doorReopen: "reabre o cartão", doorNew: "cria outro cartão",
  doorMake: "Criar porta", doorMade: "A porta {name} está pronta", doorOnce: "Copie a senha agora. Ela não aparece de novo.", doorPassword: "Senha", doorTry: "Para testar em um terminal", doorSample: "Pagamento: o banco demorou a responder", copy: "Copiar", copied: "Copiado.", copyByHand: "Está selecionado: copie pelo teclado.",
  doorNameRule: "Use letras sem acento, números, pontos, traços ou sublinhados, começando por letra ou número.", doorLimitRule: "Use um número de 1 a 1.000.", doorTaken: "Já existe uma porta com este nome.", doorsFull: "O painel já tem 50 portas. Revogue uma primeiro.", doorGone: "Esta porta não existe mais.",
  door: "Porta", doorCount: "Vezes", doorFirst: "Primeira vez", doorLast: "Última vez", doorRemoved: "Trechos privados retirados", doorCame: "Veio pela porta", doorTimes: { one: "{n} vez", other: "{n} vezes" }, byDoor: "Porta {name}",
  doorText: "Um programa enviou isto pela porta {name}. Ninguém conferiu o texto.",
  leftLimit: { one: "{n} erro da porta {name} ficou de fora desde {when}: passou de {most} por hora.", other: "{n} erros da porta {name} ficaram de fora desde {when}: passou de {most} por hora." },
  leftFull: { one: "{n} erro da porta {name} ficou de fora desde {when}. O último encontrou o painel cheio.", other: "{n} erros da porta {name} ficaram de fora desde {when}. O último encontrou o painel cheio." },
  leftMany: { one: "{n} erro da porta {name} ficou de fora desde {when}. As portas já têm aqui todos os cartões que podem ter: arquive ou apague alguns.", other: "{n} erros da porta {name} ficaram de fora desde {when}. As portas já têm aqui todos os cartões que podem ter: arquive ou apague alguns." },
  leftBusy: { one: "{n} erro da porta {name} se perdeu desde {when}: não terminou de chegar, ou veio junto com muitos outros.", other: "{n} erros da porta {name} se perderam desde {when}. O último não terminou de chegar, ou veio junto com muitos outros." }, leftSeen: "Entendi", sayLeft: "Erros da porta {name} estão ficando de fora",

  agent: "Agente", model: "Modelo", state: "Estado", created: "Criado", createdBy: "Criado por", updated: "Atualizado", updatedBy: "Atualizado por", finished: "Concluído",
  saved: "Salvo.", added: "Criado.", removed: "Apagado.", completed: "Entregue: {title}", undo: "Desfazer",

  err0: "O Boardlings não está respondendo. Ele ainda está aberto?", err401: "Digite a chave de acesso de novo.",
  err403: "O Boardlings recusou este pedido.", err404: "Este cartão não existe mais.",
  err409: "Este cartão mudou ou não pode ser editado aqui.", err413: "O texto é longo demais.", err429: "Pedidos demais. Espere um momento.",
  err503: "O Boardlings está ocupado. Tente de novo.", errOther: "Não deu certo. Nada mudou.",
  openFailed: "O painel não abriu", retry: "Tentar de novo", staleBar: "Não deu para atualizar. O que está na tela pode estar velho.",

  t3Title: "T3 Code",
  t3Off: "Não conectado", t3Approve: "Esperando aprovação", t3On: "Conectado", t3Lost: "Sem resposta", t3Again: "Aprovação vencida",
  t3NotFoundHead: "O T3 Code não foi encontrado", t3NotFoundText: "Abra o T3 Code neste computador, ou digite o endereço de um que roda em outro lugar.",
  t3FoundHead: "O T3 Code está aberto", t3FoundText: "O T3 Code abre em outra aba e pede a sua aprovação. Confira “Read only” por último, logo antes de aprovar.",
  t3ConnectingHead: "Aprove no T3 Code", t3ConnectingText: "Na aba do T3 Code, digite o código, se ele pedir. Confira “Read only” por último, logo antes de aprovar. Esta página se atualiza sozinha.",
  t3ConnectedHead: "Conectado", t3ConnectedText: { one: "Mostrando {n} conversa.", other: "Mostrando {n} conversas." },
  t3LostHead: "O T3 Code não responde", t3LostText: "O Boardlings continua tentando. Se o T3 Code estiver fechado, abra-o.",
  t3ExpiredHead: "A aprovação venceu", t3ExpiredText: "Conecte de novo para manter o painel em dia.",
  t3Since: "Desde {when}", t3Address: "Endereço", t3AddressHint: "O T3 Code mostra o endereço em Settings → Sharing & access.",
  t3AddressBad: "Use o endereço que o T3 Code mostra. Ele começa com https://, ou com http://localhost neste computador.",
  t3AddressPlain: "http só vale para um T3 Code neste computador. Para outro, use o endereço https: sem ele, o acesso viajaria sem proteção.",
  t3Elsewhere: "Usar outro endereço", t3Go: "Procurar lá", t3Move: "Trocar o endereço",
  t3MoveAsk: "Trocar para {new}? Antes, o Boardlings devolve o acesso a {old}. As conversas saem do painel até você aprovar o endereço novo. Os seus cartões ficam.",
  t3OldLeft: "O Boardlings não conseguiu devolver o acesso a {old}. Remova-o lá: Settings → Sharing & access.",
  t3ApproveThere: "Termine isto no computador onde o Boardlings roda: a aprovação volta para ele.",
  t3Look: "Procurar de novo", t3NoAnswer: "Nenhum T3 Code respondeu nesse endereço.",
  t3Example: "Este é o painel de exemplo. Para conectar o T3 Code, abra o Boardlings de novo sem “demo”.", t3OpenAgain: "Abrir a página de aprovação", t3Restart: "Começar de novo", t3ConnectAgain: "Conectar de novo",
  t3Blocked: "O navegador não abriu a aba do T3 Code. Abra pelo botão abaixo.",
  t3BadUrl: "O T3 Code deu um endereço que não é seguro, e por isso ele não foi aberto.",
  t3CodeHead: "Se o T3 Code pedir um código",
  t3Code1: "No T3 Code, abra Settings → Sharing & access e crie um código.", t3Code2: "Ou rode isto em um terminal:",
  t3Code3: "Digite o código na página do T3 Code. Depois confira “Read only” de novo: a escolha pode mudar depois do código. O Boardlings nunca pede esse código.",
  t3ReadsHead: "O que o Boardlings lê",
  t3Reads: ["Título, estado e datas", "Se espera sua resposta", "Projeto", "Agente e modelo", "Pull requests", "Link da conversa", "Quantas tarefas de fundo e subagentes ela tem", "O mesmo das máquinas ligadas no T3 Code, e os nomes delas"],
  t3NeverHead: "O que ele nunca lê", t3Never: ["Mensagens", "Código", "Arquivos", "Chaves"],
  t3Local: "O Boardlings não envia nada para fora. Ele só pergunta ao T3 Code, no endereço dele.",
  t3LocalBut: "Um agente a quem você der uma chave pode ler este painel. Um aparelho com a sua chave de acesso também.",
  t3Disconnect: "Desconectar", t3DisconnectAsk: "Desconectar o T3 Code? Os cartões dele saem do painel. Os seus ficam.", t3Stay: "Continuar conectado",
  t3Gone: "Desconectado. A permissão foi removida do T3 Code.",
  t3GoneHalf: "Desconectado aqui. O T3 Code não respondeu, então remova o Boardlings lá também: Settings → Sharing & access.",
  t3Legal: "Funciona com o T3 Code. Sem vínculo com o T3 Code nem endosso dele.",

  inTitle: "Entre", inText: "Este painel abre para as pessoas da lista dele.", inGo: "Continuar com sua conta", inKey: "Usar a chave de acesso",
  inWelcome: "Boas-vindas", inNot: "Você não entrou", inOpen: "Abrir o painel", inAgain: "Tentar de novo",
  in_welcome: "Você entrou. O painel abre sozinho.",
  in_old_link: "Esta entrada começou em outro navegador, ou há mais de dez minutos. Comece de novo.",
  in_denied: "A entrada não foi concluída na sua conta.",
  in_silent: "O serviço que confere as contas não está respondendo. Tente de novo daqui a pouco.",
  in_refused: "A resposta sobre sua conta não pôde ser confirmada, então ninguém entrou. Tente de novo. Se continuar, avise um dono deste painel.",
  in_unverified: "Sua conta não disse que este e-mail foi verificado. Verifique lá e tente de novo.",
  in_not_listed: "Esta conta não está na lista deste painel. Peça a um dono para incluir seu e-mail, ou use outra conta.",
  in_other_account: "Este e-mail já entrou com outra conta do seu provedor, então ninguém entrou. Se você trocou de conta, peça a um dono deste painel para desvincular a antiga.",
  in_crowded: "Há gente demais entrando ao mesmo tempo. Espere um momento e tente de novo.",
  in_failed: "Algo deu errado. Tente de novo.",

  enterTitle: "Digite a chave de acesso", enterText: "Este painel pede uma chave: só quem tem a chave pode abrir.",
  enterLabel: "Chave de acesso", enterHint: "Ela apareceu uma vez no terminal. Perdeu? Abra o Boardlings com --new-access-key.", enterGo: "Abrir o painel",
  enterEmpty: "Digite a chave.", enterWrong: "Essa chave não funcionou.", enterSlow: "Tentativas demais. Espere um minuto.",

  signOutAll: "Sair de todos os aparelhos", spaceClosed: "Este espaço não está mais aberto para você.", noSpaceBar: "Nenhum espaço deste painel está aberto para você agora. Fale com um dono.",
  people: "Pessoas", peopleHint: "Um dono abre tudo e muda esta lista. Um convidado abre só os espaços que você escolher, e não sabe que há outros.",
  peopleOwner: "Dono. Abre tudo.", peopleGuest: "Convidado. Abre: {names}", peopleGuestT3: "Convidado. Abre: {names}, com os cartões do T3 Code", peopleNothing: "nada", peopleYou: "Você",
  peopleSettles: "Também conclui os cartões “só você resolve” em {names}: o nome escrito lá é o desta pessoa.",
  peopleNew: "Incluir uma pessoa", peopleAdd: "Incluir", peopleAdded: "Pronto. Essa pessoa já pode entrar.", peopleChange: "Mudar", peopleRemove: "Tirar", peopleGone: "Essa pessoa saiu da lista e de todos os aparelhos.",
  peopleRemoveAsk: "Tirar {email}? Os painéis abertos dessa pessoa fecham na hora.", peopleRemoveMe: "Tirar você, {email}? Este painel fecha para você na hora.",
  peopleName: "Nos cartões: {name}",
  peopleRelease: "Desvincular conta", peopleReleased: "Conta desvinculada, e fora de todos os aparelhos.",
  peopleReleaseAsk: "Desvincular a conta de {email}? Essa pessoa sai de todos os aparelhos, e a próxima conta que entrar com este e-mail é a que fica.",
  peopleReleaseMe: "Desvincular a sua conta, {email}? Você sai de todos os aparelhos, e a próxima conta que entrar com este e-mail é a que fica.",
  peopleSpaces: "Espaços que esta pessoa abre", peopleT3: "Mostrar também os cartões do T3 Code desses espaços", peopleFull: "A lista está cheia. Tire alguém primeiro.",
  email: "E-mail", role: "Papel", roleGuest: "Convidado", roleOwner: "Dono", roleLeft: "Não está mais aqui", cancel: "Cancelar",
  badEmail: "Digite o e-mail inteiro, como ana@example.com.", needSpace: "Escolha pelo menos um espaço.", lastOwner: "Este é o último dono. Escolha outro dono primeiro.",

  untitled: "Sem título", stepFinished: "Concluiu: {title}", stepFinishedDoor: "Concluiu um cartão da porta {name}", stepSilent: "Sem sinal há 20 minutos",

  errT3Connected: "O T3 Code já está conectado.", errT3Many: "Há aprovações demais esperando. Termine uma ou espere dez minutos.",
  errT3Missing: "O T3 Code não foi encontrado. Abra-o e procure de novo.", errT3Refused: "O T3 Code não aceitou o pedido de conexão. Tente de novo.",
  errFull: "O painel está cheio. Guarde no arquivo ou apague alguns cartões primeiro.", errTooLong: "Longo demais. O título vai até 200 caracteres, a nota até 4.000, o projeto até 80 e o link até 2.000.",

  t3_stranger: "Outro usuário deste computador responde no endereço do T3 Code. O Boardlings não enviou nada para lá.",
  t3_unproven: "O Boardlings não conseguiu confirmar a tempo que o T3 Code roda com o seu usuário, por isso não enviou nada para lá. O T3 Code pode estar ocupado, ou outro usuário deste computador pode estar usando o endereço dele.",
  t3_untrusted: "O certificado deste endereço está vencido, é de outro nome ou não é confiável para o computador do Boardlings. O Boardlings não enviou nada para lá.",
  t3_other_issuer: "A resposta não veio do T3 Code que você conectou. Tente de novo.",
  t3_denied: "A conexão não foi aprovada no T3 Code.",
  t3_unfinished: "O T3 Code não concluiu a aprovação. Tente de novo.",
  t3_not_read_only: "A aprovação deu mais que “Read only”, por isso o Boardlings recusou e devolveu o acesso. Conecte de novo. Confira “Read only” por último, logo antes de aprovar: a escolha pode mudar depois que você digita um código.",
  t3_not_read_only_left: "A aprovação deu mais que “Read only”, por isso o Boardlings recusou. Conecte de novo. Confira “Read only” por último, logo antes de aprovar: a escolha pode mudar depois que você digita um código. O acesso recusado continua aberto: remova-o no T3 Code, em Settings → Sharing & access.",
  t3_not_kept: "O Boardlings não conseguiu guardar esta conexão. O Boardlings devolveu o acesso.",
  t3_not_kept_left: "O Boardlings não conseguiu guardar esta conexão. Remova este acesso no T3 Code, em Settings → Sharing & access.",
  t3_too_slow: "A aprovação levou mais de dez minutos. Tente de novo.",
  t3_revoke_there: "Não deu para falar com o T3 Code. Remova o Boardlings lá, em Settings → Sharing & access.",
  t3_ended: "O T3 Code encerrou esta conexão. Conecte de novo para continuar acompanhando.",
  t3_ended_left: "O T3 Code encerrou esta conexão. Conecte de novo para continuar acompanhando. Se o Boardlings ainda aparecer no T3 Code, remova-o lá, em Settings → Sharing & access.",
  t3_silent: "O T3 Code não está respondendo. O Boardlings continua tentando.",
  t3_strange: "O T3 Code respondeu de um jeito que o Boardlings não entende. Um dos dois pode precisar de atualização.",
  t3_done: "O T3 Code está conectado. Pode fechar esta aba e voltar ao painel.",
  t3_old_link: "Este link de aprovação não vale mais. Comece de novo pelo painel.",
  t3_failed: "Algo deu errado. Comece de novo pelo painel.",

  example: [
    "Escolher a mensagem de boas-vindas das contas novas", "Há duas versões prontas. Uma é curta, a outra mostra um exemplo.",
    "Criar um tema escuro na página de configurações", "Seguir a configuração do sistema por padrão.",
    "Corrigir o teste do checkout que falha às segundas", "Ele compara datas em dois fusos horários.",
    "Fazer a busca ignorar acentos", "Digitar \"cafe\" também deve achar \"café\".",
    "Atualizar a biblioteca de imagens", "Esperando a rodada completa de testes.",
    "Exportar as notas fiscais em CSV", "Reduzir as imagens da página inicial", "Escrever as notas da versão 2.4", "Remover a tela de login antiga", "Mostrar a data de entrega na página do pedido",
    "A curta ou a que mostra um exemplo?", "Reproduzindo a falha", "Lendo o índice da busca", "Comparando os dois fusos horários", "Esperando os testes",
    "Listando as cores em uso", "Rodando o teste 200 vezes", "Desenhando a paleta escura", "Lendo o formato da nota fiscal", "Os testes passaram, atualizando o arquivo de versões",
    "\"ß\" deve encontrar \"ss\"?", "Usando a versão curta", "Medindo a página", "Acrescentando a última regra", "Convertendo 14 imagens",
    "A exportação parou: disco cheio", "Lendo o que foi mesclado", "Tentando de novo com um lote menor", "Escrevendo o resumo",
  ],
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

/** A sentence of the example, in the language of the page. Any other text stays as it is. */
export function example(text) { const at = en.example.indexOf(text); return at < 0 ? text : table.example[at]; }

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
const clock = new Intl.DateTimeFormat(locale, { timeStyle: "short" });
/** The time of day, without the date. */
export const clockTime = (iso) => clock.format(new Date(iso));
const hourOnly = new Intl.DateTimeFormat(locale, { hour: "numeric" });
/** The hour alone, as short as the language writes it: "2 PM", "14h". */
export const hour = (iso) => { const text = hourOnly.format(new Date(iso)); return /^\d+$/.test(text) ? text + "h" : text; };
const unit = (name) => new Intl.NumberFormat(locale, { style: "unit", unit: name, unitDisplay: "short" });
const SPANS = [[86400000, unit("day")], [3600000, unit("hour")], [60000, unit("minute")]];
/** How long something has lasted, in its largest whole unit: "12 min", "3 hr". */
export function span(ms) { const [size, words] = SPANS.find(([size]) => ms >= size) || SPANS[2]; return words.format(Math.max(1, Math.floor(ms / size))); }
/** Like `when`, and only the time when it was today. */
export const lately = (iso, now) => (new Date(iso).toDateString() === new Date(now).toDateString() ? clock.format(new Date(iso)) : when(iso));
export const when = (iso) => { const date = new Date(iso); return Number.isNaN(date.getTime()) ? "" : exact.format(date); };
