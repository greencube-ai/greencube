import katex from "katex";

// Formulas written as LaTeX inside a web page the engine made. Chat answers
// render them; a web page card showed them raw: "$P(x_1, \ldots, x_n)$",
// "\oplus" (Hector, 2026-10-23, a parity-function page). Turned into MathML,
// which the app's browser draws by itself: no fonts, no script, nothing the
// card's security policy has to let in.

const SKIP_INSIDE = new Set(["script", "style", "pre", "code", "textarea", "math", "svg"]);

// $$…$$, \[…\], \(…\), and $…$ when what is inside looks like a formula
// (a backslash, ^ or _), so "$5 and $10" stays money.
const MATH = /\$\$([\s\S]+?)\$\$|\\\[([\s\S]+?)\\\]|\\\(([\s\S]+?)\\\)|\$(?!\s)([^$\n<>]{1,200}?)(?<!\s)\$/g;

function decodeEntities(text: string): string {
  return text
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&nbsp;/g, " ")
    .replace(/&amp;/g, "&");
}

function render(tex: string, display: boolean): string | null {
  try {
    // The LaTeX copy KaTeX keeps inside is dropped: it is not shown, and a page
    // read as text (copy, search, the test robot) would still find "\oplus".
    return katex
      .renderToString(decodeEntities(tex).trim(), { output: "mathml", displayMode: display, throwOnError: true })
      .replace(/<annotation[\s\S]*?<\/annotation>/g, "");
  } catch {
    return null;
  }
}

// A formula with no delimiters at all, alone in its element: "c = \sqrt{25}"
// (E2B, a Pythagoras page, 2026-10-26). Only short text whose words are LaTeX
// commands or single letters, so a sentence that mentions "\n" stays as it is.
const BARE_COMMAND = /\\(sqrt|frac|times|cdot|pm|div|leq?|geq?|neq|approx|pi|theta|alpha|beta|gamma|Delta|sum|int|infty)\b/;

function bareFormula(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed || trimmed.length > 80 || trimmed.includes("$") || !BARE_COMMAND.test(trimmed)) return false;
  const words = trimmed.replace(/\\[A-Za-z]+/g, " ").match(/[A-Za-zÀ-ÿ]{2,}/g) ?? [];
  return words.length === 0;
}

function renderText(text: string): string {
  if (!text.includes("$") && !text.includes("\\")) return text;
  if (bareFormula(text)) {
    const lead = text.match(/^\s*/)?.[0] ?? "";
    const tail = text.match(/\s*$/)?.[0] ?? "";
    const drawn = render(text.trim(), false);
    if (drawn) return lead + drawn + tail;
  }
  return text.replace(MATH, (whole, block?: string, bracket?: string, paren?: string, inline?: string) => {
    // A lone letter is a quantity too: "voltaje ($V$), corriente ($I$)" (E2B,
    // 2026-10-26). Money never is a single letter.
    if (inline !== undefined && !/[\\^_]/.test(inline) && !/^[A-Za-z]$/.test(inline.trim()) && (!/^[A-Za-z0-9 ]{0,3}[A-Za-z][ ]?[-/+=][ ]?[A-Za-z0-9 ]{1,12}$/.test(inline.trim()) || /^\d[\d.,]*[A-Za-z]+\s*-\s*\d/.test(inline.trim()))) return whole;
    const tex = block ?? bracket ?? paren ?? inline ?? "";
    return render(tex, block !== undefined || bracket !== undefined) ?? whole;
  });
}

/** The page with every formula in its text drawn as maths. Code, styles and
 *  anything already MathML or SVG are left exactly as they are. */
export function renderMathInHtml(html: string): string {
  if (!/\$|\\\(|\\\[/.test(html) && !BARE_COMMAND.test(html)) return html;
  const parts = html.split(/(<[^>]+>)/);
  const open: string[] = [];
  return parts
    .map((part) => {
      if (part.startsWith("<")) {
        const tag = part.match(/^<\s*(\/)?\s*([a-zA-Z0-9-]+)/);
        if (tag) {
          const name = tag[2].toLowerCase();
          if (SKIP_INSIDE.has(name)) {
            if (tag[1]) {
              const at = open.lastIndexOf(name);
              if (at !== -1) open.splice(at, 1);
            } else if (!part.endsWith("/>")) {
              open.push(name);
            }
          }
        }
        return part;
      }
      return open.length ? part : renderText(part);
    })
    .join("");
}
