// Run: node src/lib/highlight.test.mjs   (from site/)
import assert from "node:assert/strict";
import { tokenize } from "./highlight.mjs";

const classOf = (src, word, lang) =>
  tokenize(src, lang).find(([, text]) => text.includes(word))?.[0];

// Highlighting must never change the text, or the caret drifts off it.
const src =
  '// c\nmodule M {\n  out y: bits[8]\n  y = a <- 0x1F "s\n}\n/* open';
assert.equal(
  tokenize(src)
    .map(([, t]) => t)
    .join(""),
  src,
);

assert.equal(classOf("module M {", "module"), "kw");
assert.equal(classOf("thoguthi M {", "thoguthi"), "kw");
assert.equal(classOf("தொகுதி M {", "தொகுதி"), "kw");
assert.equal(classOf("out y: bits[8]", "bits"), "type");
assert.equal(classOf("// module", "module"), "com");
// A keyword inside a longer name stays plain, in Latin and in Tamil.
assert.equal(classOf("inout_count = 1", "inout_count"), "");
assert.equal(classOf("என்_in = 1", "என்_in"), "");
assert.equal(classOf("assign y = 8'd1;", "assign", "verilog"), "kw");
assert.equal(classOf("assign y = 8'd1;", "8'd1", "verilog"), "num");

console.log("highlight.test.mjs: all assertions passed");
