// Runs before the first paint, so the page never flashes in the wrong theme or in the wrong language.
import { init } from "/theme.js";
import { translate } from "/strings.js";
init();
translate();
