// Finds the texts written inside the files of the page, so that a test can tell which ones a person would read.

/** The strings of a JavaScript file, each with the code just before it and just after. A template gives its fixed parts. */
export function strings(source) {
  const found = [], stack = []; // stack: how deep in braces each open template is
  let at = 0, code = "", depth = 0;
  const text = (end) => {
    let out = "";
    for (; at < source.length; at++) {
      const c = source[at];
      if (c === "\\") { out += source[at + 1] === "u" ? "\\u" : source[at + 1]; at++; }
      else if (c === end) { at++; return [out, true]; }
      else if (end === "`" && c === "$" && source[at + 1] === "{") { at += 2; return [out, false]; }
      else out += c;
    }
    throw new Error("A string without an end: " + out.slice(0, 60));
  };
  const template = () => { const before = code, [out, whole] = text("`"); found.push({ text: out, before, after: source.slice(at, at + 160), template: true }); code += whole ? "``" : "`${"; if (!whole) stack.push(depth++); };
  while (at < source.length) {
    const c = source[at], two = source.slice(at, at + 2);
    if (two === "//") { at = source.indexOf("\n", at); if (at < 0) break; }
    else if (two === "/*") at = source.indexOf("*/", at) + 2;
    else if (c === '"' || c === "'") { at++; const before = code, [out] = text(c); found.push({ text: out, before, after: source.slice(at, at + 160) }); code += JSON.stringify(out.slice(0, 40)); }
    else if (c === "`") { at++; template(); }
    else if (c === "/" && /(^|[=(,:;!&|?{}[\n]|=>|return)\s*$/.test(code)) { // a pattern, not a division
      let list = false;
      for (at++; at < source.length && (list || source[at] !== "/"); at++) { if (source[at] === "\\") at++; else if (source[at] === "[") list = true; else if (source[at] === "]") list = false; }
      at++;
      code += "/ /";
    }
    else {
      if (c === "{") depth++;
      if (c === "}" && --depth === stack.at(-1)) { stack.pop(); at++; template(); continue; }
      code += c;
      at++;
    }
  }
  return found.map((x) => ({ ...x, before: x.before.slice(-160).replace(/\s+/g, " ") }));
}

/** The texts and labels of an HTML file, each with the key it has in web/strings.js. */
export function markup(html) {
  const found = [], body = html.replace(/<!--[\s\S]*?-->/g, "");
  for (const [, tag, attributes, text] of body.matchAll(/<(\w+)((?:\s[^>]*)?)>([^<]*)/g)) {
    const get = (name) => new RegExp(`\\s${name}="([^"]*)"`).exec(attributes)?.[1];
    if (text.trim()) found.push({ tag, text: text.trim(), key: get("data-t") });
    for (const name of ["title", "aria-label", "placeholder", "alt", "value", "aria-description"]) if (get(name)) found.push({ tag, text: get(name), key: undefined });
  }
  for (const [, text] of body.matchAll(/<\/\w+>([^<]*)/g)) if (text.trim()) found.push({ tag: "loose", text: text.trim(), key: undefined });
  return found;
}
