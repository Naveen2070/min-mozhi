// A small highlighter for the live editors. The Min-Mozhi rules are the VS Code
// grammar's own, so all three keyword flavors stay in step with it.
import grammar from "../../../editors/vscode/syntaxes/mimz.tmLanguage.json" with { type: "json" };

const repo = grammar.repository;
const rule = (cls, source) => [cls, new RegExp(source, "uy")];

const MIMZ = [
  rule("com", "//[^\\n]*|/\\*[\\s\\S]*?(?:\\*/|$)"),
  rule("str", '"[^"\\n]*"?'),
  ...[
    ["kw", "keywords-declaration"],
    ["kw", "keywords-control"],
    ["num", "keywords-constant"],
    ["kw", "keywords-logical-words"],
    ["type", "types"],
    ["name", "builtins"],
    ["num", "numbers"],
  ].map(([cls, key]) => rule(cls, repo[key].match)),
  ...repo.operators.patterns.map((p) => rule("kw", p.match)),
];

const VERILOG = [
  rule("com", "//[^\\n]*"),
  rule(
    "kw",
    "(?<![\\w$])(?:module|endmodule|parameter|localparam|input|output|wire|reg|signed|assign|always|initial|posedge|negedge|begin|end|if|else|case|endcase|default|function|endfunction)(?![\\w$])",
  ),
  rule("num", "\\d*'s?[bdhBDH][0-9a-fA-FxXzZ_]+|(?<![\\w$])\\d+(?![\\w$])"),
];

/** A whole word is skipped in one step, so no rule can match inside a name. */
const WORD = /[\p{L}\p{M}\p{N}_$]+|[\s\S]/uy;

/** Split `source` into `[class, text]` pairs; class "" is plain text. */
export function tokenize(source, language = "mimz") {
  const rules = language === "verilog" ? VERILOG : MIMZ;
  const out = [];
  const push = (cls, text) => {
    const last = out[out.length - 1];
    if (last && last[0] === cls) last[1] += text;
    else out.push([cls, text]);
  };
  for (let i = 0; i < source.length;) {
    let cls = "";
    let match = null;
    for (const [c, re] of rules) {
      re.lastIndex = i;
      match = re.exec(source);
      if (match) {
        cls = c;
        break;
      }
    }
    if (!match) {
      WORD.lastIndex = i;
      match = WORD.exec(source);
    }
    push(cls, match[0]);
    i += match[0].length;
  }
  return out;
}
