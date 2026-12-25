import assert from "node:assert/strict";
import { renderToStaticMarkup } from "react-dom/server";
import { InlineMarkdown, Markdown, withoutLineBreakTags } from "../src/components/Markdown";

const drawn = (content: string) => renderToStaticMarkup(<Markdown content={content} />);

const table = drawn("| Tent | Notes |\n| --- | --- |\n| Dome | **Light.**<br>Two poles<BR/>one bag<br />easy |");
assert.match(table, /<td><strong>Light\.<\/strong><br\/>\s*Two poles<br\/>\s*one bag<br\/>\s*easy<\/td>/);
assert.ok(!table.includes("&lt;br"), table);
assert.match(drawn("Dry it first.<br>Then fold it."), /first\.<br\/>\s*Then/);
assert.match(renderToStaticMarkup(<InlineMarkdown content="Pole<br>Peg" />), /Pole<br\/>\s*Peg/);

// Code keeps its tags, and no other tag becomes one.
assert.ok(drawn("Write `<br>` for a line break.").includes("<code>&lt;br&gt;</code>"));
assert.ok(drawn("```html\n<p>a<br>b</p>\n```").includes("&lt;br&gt;"));
for (const other of ["a <b>bold</b> b", "a <script>alert(1)</script> b", 'a <br onclick="x()"> b', "a <img src=x onerror=y> b"]) {
  const html = drawn(other);
  assert.ok(!/<(b|script|br|img)\b/.test(html) && html.includes("&lt;"), html);
}

assert.equal(withoutLineBreakTags("| a <br> b<br/>c | `<br>` |"), "| a b c | `<br>` |");
console.log("line breaks: ok");
