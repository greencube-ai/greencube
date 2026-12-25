// "<br>" is how Markdown breaks a line inside a table cell, and Qwen writes it there. The chat renders no raw HTML (see
// `Markdown`), so the tag stood in the cell as text. This one tag, alone, is a line break; any other stays as written.

const LINE_BREAK_TAG = /^<br\s*\/?>$/i;

interface Node {
  type: string;
  value?: string;
  children?: Node[];
}

/** For remark: code is a node of its own kind, so a "<br>" in it stays. */
export function lineBreakTags() {
  const walk = (node: Node) => {
    // A node without children keeps no such field: an undefined one is taken for a list, and a formula's crashed the app.
    if (!node.children) return;
    node.children = node.children.map((child) => {
      walk(child);
      return child.type === "html" && LINE_BREAK_TAG.test(child.value?.trim() ?? "") ? { type: "break" } : child;
    });
  };
  return walk;
}
