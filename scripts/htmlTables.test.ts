import assert from "node:assert/strict";
import { htmlTablesAsMarkdown } from "../src/lib/htmlTables";

// A small engine's table written as HTML, over several lines, with a title on the tag.
const reply = `Here is the comparison:

<table title="Planets">
<thead>
<tr>
<th>Planet</th>
<th>Moons</th>
</tr>
</thead>
<tbody>
<tr>
<td>Earth</td>
<td>1</td>
</tr>
<tr>
<td><b>Mars</b> &amp; co</td>
<td>2 | two</td>
</tr>
</tbody>
</table>`;
const out = htmlTablesAsMarkdown(reply);
assert.ok(!out.includes("<t"), "no tags left");
assert.ok(out.includes("| Planet | Moons |\n| --- | --- |\n| Earth | 1 |"), "header, rule and rows");
assert.ok(out.includes("| Mars & co | 2 \\| two |"), "inner tags dropped, entities read, pipes escaped");
assert.ok(out.startsWith("Here is the comparison:"), "the text around it stays");

// Rows of different lengths are padded to the widest.
assert.ok(htmlTablesAsMarkdown("<table><tr><th>A</th><th>B</th><th>C</th></tr><tr><td>1</td></tr></table>").includes("| 1 |  |  |"));

// Left as written: no table, a table with one row, one column, or not closed (still streaming).
assert.equal(htmlTablesAsMarkdown("No table here, only a <b>tag</b>."), "No table here, only a <b>tag</b>.");
const oneRow = "<table><tr><th>A</th><th>B</th></tr></table>";
assert.equal(htmlTablesAsMarkdown(oneRow), oneRow);
const oneColumn = "<table><tr><th>A</th></tr><tr><td>1</td></tr></table>";
assert.equal(htmlTablesAsMarkdown(oneColumn), oneColumn);
const open = "<table><tr><th>A</th><th>B</th></tr><tr><td>1</td>";
assert.equal(htmlTablesAsMarkdown(open), open);

console.log("htmlTables: all checks passed");
