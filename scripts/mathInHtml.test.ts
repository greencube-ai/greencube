import assert from "node:assert/strict";
import { renderMathInHtml } from "../src/lib/mathInHtml";

// The parity page from 2026-10-23: inline, display and a table header.
const page = `<style>.x{color:#28a745}</style>
<p>A parity function $P(x_1, x_2, \\ldots, x_n)$ outputs 1.</p>
<p>$$P(x_1, x_2) = x_1 \\oplus x_2$$</p>
<th>$x_1$</th>
<script>const price = "$" + cost; const tex = "$x_1$";</script>
<pre>$x^2$</pre>
<p>It costs $5 and $10.</p>`;
const out = renderMathInHtml(page);
assert.ok(!out.includes("\\ldots") && !out.includes("\\oplus"), "formulas in text are drawn");
assert.ok((out.match(/<math/g) || []).length === 3, "three formulas in text");
assert.ok(out.includes('display="block"'), "a $$ formula is a block");
assert.ok(out.includes('const tex = "$x_1$"'), "scripts are untouched");
assert.ok(out.includes("<pre>$x^2$</pre>"), "code blocks are untouched");
assert.ok(out.includes("It costs $5 and $10."), "money stays money");
assert.ok(out.includes(".x{color:#28a745}"), "styles are untouched");

// \( \) and \[ \], an entity inside a formula, and a page with no maths.
const other = renderMathInHtml("<p>\\(a &lt; b\\) and \\[x^2\\]</p>");
assert.equal((other.match(/<math/g) || []).length, 2);
assert.equal(renderMathInHtml("<p>No maths here.</p>"), "<p>No maths here.</p>");
// Broken LaTeX is left as written rather than lost.
assert.ok(renderMathInHtml("<p>$\\frac{1$</p>").includes("$\\frac{1$"));

// E2B, 2026-10-26: a lone letter in dollars, and a formula with no delimiters.
const ohm = renderMathInHtml("<p>voltaje ($V$), corriente ($I$) y resistencia ($R$)</p>");
assert.equal((ohm.match(/<math/g) || []).length, 3, "lone letters are quantities");
assert.ok(!ohm.includes("$V$"));
const bare = renderMathInHtml("<p>c = \\sqrt{25}</p>");
assert.ok(bare.includes("<math") && !bare.includes("\\sqrt"), "a bare formula alone in its element is drawn");
// A sentence that only mentions a command is left alone.
const prose = "<p>Type \\sqrt in the editor to write a square root.</p>";
assert.equal(renderMathInHtml(prose), prose);
console.log("mathInHtml: all good");

const simple = renderMathInHtml("<p>A path has $n-1$ edges.</p><p>From $5m-10m$ or $5-10$.</p>");
assert.ok((simple.match(/<math/g) || []).length === 1, "$n-1$ is drawn, ranges of money are not");
