import assert from "node:assert/strict";
import { renderToStaticMarkup } from "react-dom/server";
import { InlineMarkdown, Markdown, withoutLineBreakTags } from "../src/components/Markdown";
import { PlainIfItFails } from "../src/components/messages/PlainIfItFails";

const drawn = (content: string) => renderToStaticMarkup(<Markdown content={content} />);

const table = drawn("| Tent | Notes |\n| --- | --- |\n| Dome | **Light.**<br>Two poles<BR/>one bag<br />easy |");
assert.match(table, /<td><strong>Light\.<\/strong><br\/>\s*Two poles<br\/>\s*one bag<br\/>\s*easy<\/td>/);
assert.ok(!table.includes("&lt;br"), table);
assert.match(drawn("Dry it first.<br>Then fold it."), /first\.<br\/>\s*Then/);
assert.match(renderToStaticMarkup(<InlineMarkdown content="Pole<br>Peg" />), /Pole<br\/>\s*Peg/);

// A formula has no children, and says so by having no such field: given an empty one, the whole chat went down.
for (const formula of ["$$\\frac{a}{b}$$", "$$\nx^2 + 1\n$$", "The area is \\(\\pi r^2\\).", "\\[E = mc^2\\]", "Half of $-8$ is $x_1$.", "| a | b |\n| --- | --- |\n| $$x^2$$<br>two | 3 |"]) {
  assert.ok(drawn(formula).includes('class="katex'), formula);
  assert.ok(renderToStaticMarkup(<InlineMarkdown content={formula} />).includes('class="katex'), formula);
}
// Everything else an answer holds.
for (const other of ["# Title\n\n---\n\n> said\n\n- [x] done\n- [ ] not yet", "![a](https://example.com/a.png) [b][1] a[^1]\n\n[1]: https://example.com\n[^1]: note", "<div>block</div>\n\n~~old~~  \nnew", ""]) {
  drawn(other);
}

// Alone on a line, also twice, it is an empty line, and what stands under it is still Markdown.
for (const alone of ["Fold it.\n<br>\n**Then** pack it.", "Fold it.\n<br>\n<br/>\n**Then** pack it.", "Fold it.\r\n<br />\r\n**Then** pack it."]) {
  const html = drawn(alone);
  assert.ok(!html.includes("&lt;br") && html.includes("<strong>Then</strong>"), html);
}
assert.ok(drawn("```html\n<p>a</p>\n<br>\n<p>b</p>\n```").includes("&lt;br&gt;"));

// A price keeps its one dollar sign: beside another price, in bold, and between maths marks.
const words = (html: string) => html.replace(/<annotation[\s\S]*?<\/annotation>/g, "").replace(/<[^>]+>/g, "");
for (const [written, shown] of [
  ["| Item | Month | Year |\n|---|---|---|\n| Rent | $310.20 | $3,722.40 |", "$310.20$3,722.40"],
  ["From **$7.10** to **$9.30** a kilo.", "From $7.10 to $9.30 a kilo."],
  ["Total = $12 + $30 = $42", "Total = $12 + $30 = $42"],
  ["It is ($\\$61$) against ($\\$75$).", "It is ($61) against ($75)."],
]) {
  assert.ok(words(drawn(written)).includes(shown), words(drawn(written)));
}
const sum = drawn("Left: $\\$70 - \\$25 = \\$45$.");
assert.ok(sum.includes("katex") && !words(sum).includes("$$"), sum);
const perLitre = drawn("Oil: $9 / 4 \\approx \\$2.25$");
assert.ok(perLitre.includes("katex") && !words(perLitre).includes("approx"), perLitre);
assert.ok(drawn("so $x = 4$ and $P(A|B)$").match(/class="katex"/g)?.length === 2);

// An answer that cannot be drawn stands as it was written, until there is new text to try.
const answer = new PlainIfItFails({ text: "a **b**", children: "drawn" });
assert.equal(answer.render(), "drawn");
answer.state = { ...answer.state, ...PlainIfItFails.getDerivedStateFromError() };
assert.equal(PlainIfItFails.getDerivedStateFromProps({ text: "a **b**" }, answer.state), null);
assert.ok(renderToStaticMarkup(answer.render()).includes("a **b**"));
assert.deepEqual(PlainIfItFails.getDerivedStateFromProps({ text: "a **b** c" }, answer.state), { text: "a **b** c", failed: false });

// Code keeps its tags, and no other tag becomes one.
assert.ok(drawn("Write `<br>` for a line break.").includes("<code>&lt;br&gt;</code>"));
assert.ok(drawn("```html\n<p>a<br>b</p>\n```").includes("&lt;br&gt;"));
for (const other of ["a <b>bold</b> b", "a <script>alert(1)</script> b", 'a <br onclick="x()"> b', "a <img src=x onerror=y> b"]) {
  const html = drawn(other);
  assert.ok(!/<(b|script|br|img)\b/.test(html) && html.includes("&lt;"), html);
}

assert.equal(withoutLineBreakTags("| a <br> b<br/>c | `<br>` |"), "| a b c | `<br>` |");
// A number with a space between its thousands is a number, and a price before another keeps its dollar sign.
const wide = drawn("| Planet | km |\n| --- | --- |\n| Earth | $12 756$ |\n| Jupiter | $142 984,5$ |");
assert.ok(wide.includes("<td>12 756</td>") && wide.includes("<td>142 984,5</td>"), wide);
assert.ok(drawn("From $12 756 to $13 100.").includes("From $12 756 to $13 100."));
console.log("line breaks: ok");
