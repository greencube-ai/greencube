import { isWebImage } from "../lib/webImage";
import { htmlTablesAsMarkdown } from "../lib/htmlTables";
import { lineBreakLinesEmptied, lineBreakTags } from "../lib/lineBreakTags";
import { PlainIfItFails } from "./messages/PlainIfItFails";
import { Children, useLayoutEffect, useRef, useState, type ComponentPropsWithoutRef, type ReactNode } from "react";
import ReactMarkdown, { defaultUrlTransform } from "react-markdown";
import remarkGfm from "remark-gfm";
import remarkBreaks from "remark-breaks";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
import {
  citationNumber,
  parseSourceFooter,
  type ChatSource,
} from "../utils/sourceCitations";
import { t } from "../i18n";

// Normalize LaTeX delimiters some models emit (\( \) and \[ \]) to the $/$$
// form remark-math understands, so formulas render whichever convention the
// model picked. Incomplete delimiters mid-stream simply don't match and render
// as-is until the closing token arrives.
//
// Maths is RENDERED, the way any chat assistant shows it — a real fraction, a
// real square root. (For one day it was flattened into plain text instead, and
// the quadratic formula came out as "x = (-b ± √(b^2 - 4ac)) / (2a)"; Hector:
// "let them write the math well, like any other AI writes it".)
//
// Two forms reach KaTeX:
//   * DISPLAY — an equation on its own line. remark-math only treats `$$` as a
//     block when the dollars sit on lines of their own, so `\[…\]` and a line
//     that is nothing but `$$…$$` are both rewritten into that fenced shape.
//   * INLINE — `$$…$$` inside a sentence. Single-dollar maths stays OFF (see
//     MATH_OPTIONS: "$200 billion … $1,200" must never become an equation), so
//     inline maths travels as double dollars, which remark-math renders inline
//     when single dollars are off.
// Opened with two dollars and closed with one: "$$v = 0 + (2)(5) = 10$ m/s"
// showed its dollars, and the next "$$" on the page paired with the stray one
// (Mellum, 2026-10-30). Only on a line with one "$$" and no other dollar after
// the one closing it, so a whole "$$…$$" followed by a price is left alone,
// and never inside code ("echo $$ $HOME") (review, 2026-10-30).
// Prices with both dollars doubled: "Cost Range: $$3 to $$15 per month" showed as
// raw maths (E2B, 2026-11-02). Every "$$" on the line opens a number, and the line
// has nothing maths needs. "$$3x + 2 = 5$$" and "$$5$$" do not qualify.
function pricesNotMath(line: string): string {
  const pairs = (line.match(/\$\$/g) ?? []).length;
  const numbers = (line.match(/\$\$\d/g) ?? []).length;
  return numbers > 0 && pairs === numbers && !/[=^\\]/.test(line) ? line.replace(/\$\$(?=\d)/g, () => "$") : line;
}

function closeHalfClosedMath(text: string): string {
  return text
    .split(/(```[\s\S]*?```|`[^`\n]*`)/g)
    .map((part) =>
      part.startsWith("`")
        ? part
        : part
            .split("\n")
            .map(pricesNotMath)
            .map((line) =>
              (line.match(/\$\$/g) ?? []).length === 1
                ? line.replace(/(?<!\$)\$\$([^$\n]+?)\$(?!\$)(?=[^$\n]*$)/, (_m, body) => `$$${body}$$`)
                : line,
            )
            .join("\n"),
    )
    .join("");
}

// LaTeX commands an engine writes in a formula.
const BARE_LATEX = /\\(?:times|text|frac|cdot|circ|sqrt|div|pm|approx|leq?|geq?|neq|pi|Delta|alpha|beta|theta|lambda|mu|sigma|sum|int|infty|rightarrow|to|quad)(?![A-Za-z])/g;

/** A line of LaTeX written with no maths marks around it is drawn as maths: E4B wrote
 *  "Area of walls = 2 \times (\text{Length} \times \text{Height})" and it showed as code
 *  (robot, 2026-11-02). Words before the formula stay words; code blocks are left alone. */
export function bareLatexAsMath(text: string): string {
  let fenced = false;
  let inFormula = false;
  return text
    .split("\n")
    .map((line) => {
      if (/^\s*(```|~~~)/.test(line)) fenced = !fenced;
      // Inside a formula block already: "$$" alone on a line, "\[" or \begin{…} until it ends.
      const oddDollars = (line.match(/\$\$/g)?.length ?? 0) % 2 === 1;
      if (inFormula) {
        if (oddDollars || /\\\]|\\end\{/.test(line)) inFormula = false;
        return line;
      }
      if (!fenced && (oddDollars || (/\\\[/.test(line) && !/\\\]/.test(line)) || (/\\begin\{/.test(line) && !/\\end\{/.test(line)))) {
        inFormula = true;
        return line;
      }
      // Dollars for money in a line of LaTeX: "$150 \text{ (avg rate)} \times 18 = $2,700$"
      // showed as code (Qwen, robot 2026-11-03). A "$" before a number is a dollar sign,
      // and one left at the end closes nothing.
      // A line that is one whole formula, "$1001_2 = (1 \times 2^3) + … = 9$", is maths:
      // its first "$" before a digit is no price (E2B, binary to hex, Hector 2026-11-05).
      const wholeFormula = /^\s*(?:[-*+]\s+|\d+[.)]\s+)?\$[^$]+\$[.,;:!?]?\s*$/.test(line);
      if (!fenced && !wholeFormula && (line.match(BARE_LATEX)?.length ?? 0) >= 2 && /\$\d/.test(line)) {
        const priced = line.replace(/(?<!\\)\$(?=\d)/g, "\\$").replace(/(?<!\\)\$(?=[.,;:!?]?\s*$)/, "");
        if (!/(?<!\\)\$/.test(priced)) line = priced;
      }
      if (fenced || /[$`]|\\\(|\\\[|\\begin\{/.test(line.replace(/\\\$/g, ""))) return line;
      const commands = line.match(BARE_LATEX)?.length ?? 0;
      if (commands === 0 || (commands === 1 && !/[{^_]/.test(line))) return line;
      const [, marker, rest] = line.match(/^(\s*(?:[-*+]\s+|\d+[.)]\s+)?)(.*)$/) ?? ["", "", line];
      // Where the formula starts: its first command, number, bracket or brace.
      const at = rest.search(/[\\0-9([{]/);
      const words = at > 0 ? rest.slice(0, at) : "";
      // "\text{^\circ F}": a degree sign inside text is not text.
      const written = (at > 0 ? rest.slice(at) : rest).trim().replace(/\\text\{\s*\^\\circ\s*([^}]*)\}/g, "{}^\\circ\\text{$1}");
      // The full stop ends the sentence, not the formula.
      const formula = written.replace(/[.,;:]$/, "");
      const stop = written.slice(formula.length);
      if (!formula) return line;
      return words.trim() || marker.trim() ? `${marker}${words}$$${formula}$$${stop}` : `$$\n${written}\n$$`;
    })
    .join("\n");
}

/** Where a line's text starts: its spaces, and past a list marker ("1. ", "* ").
 *  A display formula moved onto lines of its own keeps that indent, so it stays
 *  inside its list item. At column 0 it ended the item: the numbered list started
 *  again after it, and the next indented line became a code block that showed
 *  "$$(0, 0)$$" as typed (E4B and Qwen, robot, 2026-11-05). */
function contentIndent(line: string): string {
  const m = line.match(/^([ \t]*)((?:[-*+]|\d+[.)])[ \t]+)?/);
  return (m?.[1] ?? "") + " ".repeat(m?.[2]?.length ?? 0);
}

function displayBlock(indent: string, body: string): string {
  const lines = body.trim().split("\n").map((l) => indent + l.trim());
  return `${indent}$$\n${lines.join("\n")}\n${indent}$$`;
}

/** A LaTeX list is a Markdown list: "\begin{itemize} \item Tt: 1 \item tt: 1 \end{itemize}"
 *  showed as typed under a genetics answer (E2B, robot, 2026-11-05). Outside code only. */
export function latexListsAsMarkdown(text: string): string {
  return text
    .split(/(```[\s\S]*?```|`[^`\n]*`)/g)
    .map((part) =>
      part.startsWith("`")
        ? part
        : part.replace(/\\begin\{(itemize|enumerate)\}([\s\S]*?)\\end\{\1\}/g, (_m, kind: string, body: string) => {
            const items = body.split(/\\item\b/).map((item) => item.trim()).filter(Boolean);
            return items.length ? `\n${items.map((item, i) => `${kind === "enumerate" ? `${i + 1}.` : "-"} ${item}`).join("\n")}\n` : _m;
          }),
    )
    .join("");
}

export function normalizeMath(text: string): string {
  // Never inside a fenced code block: a regex such as r"^\(\d+$" is code, and the
  // "\(...$" repair below turned it into a formula (review, 2026-11-05).
  return text
    .split(/(^[ \t]*```[\s\S]*?^[ \t]*```[ \t]*$)/gm)
    .map((part, i) => (i % 2 === 1 ? part : normalizeMathOutsideFences(part)))
    .join("");
}

// LaTeX text commands written outside a formula show as raw code: "FADH	extsubscript{2}" came back as typed
// (set j, m55, 30 Nov). Sub- and superscripts become the characters themselves, bold and italic become Markdown,
// and "\textsterling 34" is £34 (Cube 4B, 14 Dec).
const SIGN: Record<string, string> = { textsterling: "£", pounds: "£", texteuro: "€", euro: "€", textyen: "¥", textcent: "¢", textdegree: "°" };
const SUB: Record<string, string> = { "0": "₀", "1": "₁", "2": "₂", "3": "₃", "4": "₄", "5": "₅", "6": "₆", "7": "₇", "8": "₈", "9": "₉", "+": "₊", "-": "₋", "=": "₌", "(": "₍", ")": "₎" };
const SUP: Record<string, string> = { "0": "⁰", "1": "¹", "2": "²", "3": "³", "4": "⁴", "5": "⁵", "6": "⁶", "7": "⁷", "8": "⁸", "9": "⁹", "+": "⁺", "-": "⁻", "=": "⁼", "(": "⁽", ")": "⁾", n: "ⁿ" };
export function plainTextCommands(text: string): string {
  const mapped = (body: string, table: Record<string, string>) => (Array.from(body).every((c) => table[c]) ? Array.from(body).map((c) => table[c]).join("") : body);
  return text
    .replace(/\\textsubscript\{([^{}]{1,12})\}/g, (_m, body: string) => mapped(body, SUB))
    .replace(/\\textsuperscript\{([^{}]{1,12})\}/g, (_m, body: string) => mapped(body, SUP))
    .replace(/\\textbf\{([^{}]{1,200})\}/g, "**$1**")
    .replace(/\\textit\{([^{}]{1,200})\}/g, "*$1*")
    .replace(/\\emph\{([^{}]{1,200})\}/g, "*$1*")
    .replace(/\\(textsterling|pounds|texteuro|euro|textyen|textcent|textdegree)(?![a-zA-Z])(?:\{\}|[ \t]+(?=\d))?/g, (_m, name: string) => SIGN[name]);
}

// Bare LaTeX math environments ("\begin{cases}...\end{cases}", "\begin{aligned}...\end{aligned}")
// emitted outside any $$, \[...\], \(...\), or $...$ delimiters render as literal raw text unless
// wrapped in math delimiters before Markdown parses escapes.
const BARE_MATH_ENV = /\\begin\{(cases|dcases|rcases|aligned|align\*?|equation\*?|gather\*?|split|matrix|pmatrix|bmatrix|Bmatrix|vmatrix|Vmatrix|smallmatrix|array)\}([\s\S]*?)\\end\{\1\}/g;
const MULTIROW_ENV = /^(?:cases|dcases|rcases|aligned|align\*?|gather\*?|split|.*matrix|array)$/;

export function wrapBareMathEnvironments(text: string): string {
  if (!text.includes("\\begin{")) return text;
  // Leave already-delimited math and inline code untouched.
  return text
    .split(/(`[^`\n]*`|\$\$[\s\S]*?\$\$|\\\[[\s\S]*?\\\]|\\\([\s\S]*?\\\)|(?<![\\$])\$[^$\n]+?\$(?!\$))/g)
    .map((part, i) => {
      if (i % 2 === 1 || !part.includes("\\begin{")) return part;
      return part.replace(BARE_MATH_ENV, (whole, env: string, body: string) => {
        let fixedBody = body;
        // If a multi-row environment has no `\\` at all and contains a stray `\ ` row separator
        // (e.g. `a + b = 5 \ a - b = 1`), restore `\\` so KaTeX stacks the rows cleanly.
        if (MULTIROW_ENV.test(env) && !body.includes("\\\\") && /(?<!\\)\\[ \t]+(?=[A-Za-z0-9(\-+])/.test(body)) {
          fixedBody = body.replace(/(?<!\\)\\[ \t]+(?=[A-Za-z0-9(\-+])/g, "\\\\ ");
        }
        const rebuilt = `\\begin{${env}}${fixedBody}\\end{${env}}`;
        return whole.includes("\n") ? `\n$$\n${rebuilt}\n$$\n` : `$$${rebuilt}$$`;
      });
    })
    .join("");
}

function normalizeMathOutsideFences(text: string): string {
  const math = closeHalfClosedMath(bareLatexAsMath(wrapBareMathEnvironments(latexListsAsMarkdown(plainTextCommands(text)))))
    .replace(/\\\[((?:.|\n)+?)\\\]/g, (_m, body: string, at: number, whole: string) => {
      const line = whole.slice(whole.lastIndexOf("\n", at - 1) + 1, at);
      return `\n${displayBlock(contentIndent(line), body)}\n`;
    })
    // An inline formula never runs past a blank line, a display block or the
    // next "\(": E4B wrote "(\(-))" with no closing "\)", and the next "\)"
    // two paragraphs down took the display formula in between as text
    // (2026-10-24). Unclosed, it now stays as typed.
    .replace(/\\\(((?:(?!\\\(|\n\s*\n|\$\$)[\s\S])+?)\\\)/g, (_m, body) => `$$${chemistryUpright(body)}$$`)
    // Opened with "\(" and closed with "$": "(\tan(35^\circ) \approx 0.7002$" showed as
    // typed (E4B, robot, 2026-11-05).
    .replace(/\\\(((?:(?!\\\)|\\\()[^\n$])+?)\$(?!\$)/g, (_m, body) => `$$${body}$$`)
    .replace(/^([ \t]*)\$\$([^\n$]+?)\$\$[ \t]*$/gm, (_m, indent: string, body: string) => displayBlock(indent, body))
    // A full stop left alone on the line after a formula block (E4B, 2026-11-05).
    .replace(/^([ \t]*\$\$)\n[ \t]*[.,;:][ \t]*$/gm, "$1");
  return ruleOnItsOwnLine(math);
}

// Single-dollar maths the model wrote anyway — `$\text{CO}_2$`, `$x^2$` — is
// promoted to inline maths so it renders instead of showing its dollar signs
// and backslashes ("weird things that contain like code and dollar signs", a
// Spanish explanation of a diesel engine, 2026-09-17). Only when the inside
// actually looks like LaTeX — a backslash, ^, _ or a brace — or like plain
// maths: a lone number ("$4$", "$-8$", "$1.1$"), a lone letter ("$x$"), or a
// short expression with =, <, >, + or * and no word in it. "Half of $-8$ is
// $-4$" kept its dollar signs until 2026-10-04 (Hector and friends). Money
// never matches: "$200 billion and $1,200 a year" has words between the signs.
// No bare % in the number rule: in LaTeX it starts a comment.
// A run of letters that reads as a word, not as symbols multiplied: "mgh",
// "nRT" and "sin" are maths; "billion" and "year" are words. "$ U = mgh $"
// stayed as typed because any three letters counted as a word (Mellum,
// 2026-10-28).
const MATH_NAMES = new Set(["sin", "cos", "tan", "log", "ln", "exp", "sqrt", "lim", "max", "min", "mod", "det", "sen", "tg"]);
// Letters only: À-ÿ also held × and ÷, so "$V = a×b×c$" read as a word and
// stayed as typed. Money words in capitals ("TAX", "USD") are words; other
// capitals are symbols ("$ATP → ADP + P$", "$MCD(12, 18)$"), and so is a run
// with a capital inside it ("nRT") (code reviews, 2026-10-29).
const MONEY_WORDS = new Set(["USD", "EUR", "GBP", "TAX", "VAT", "IVA", "MXN", "ARS", "COP", "CLP"]);
function hasWord(b: string): boolean {
  return (b.match(/[A-Za-zÀ-ÖØ-öø-ÿ]{3,}/g) ?? []).some((run) => {
    if (MATH_NAMES.has(run.toLowerCase())) return false;
    if (run === run.toUpperCase()) return MONEY_WORDS.has(run);
    return /[aeiouáéíóúAEIOU]/.test(run) && !/[A-Z]/.test(run.slice(1));
  });
}

export function looksLikeInlineMath(body: string): boolean {
  const b = body.trim();
  return (
    /[\\^_{}]/.test(b) ||
    /^-?\d[\d.,]*$/.test(b) ||
    // One or two letters: "$x$", "$du$" (E2B, robot, 2026-11-02).
    /^[A-Za-z]{1,2}$/.test(b) ||
    /^\d+[A-Za-z]$/.test(b) ||
    // A lone sign: "the root using $ - $" (Mellum, 2026-10-24).
    /^[-+−±∓×÷=<>]$/.test(b) ||
    (/[=<>+*]/.test(b) && !hasWord(b) && b.length <= 40) ||
    // Numbers and signs alone, however long: "$3 + 4 + 5 + 6 + 6 + 7 + 7 + 7 + 8 + 9 = 62$"
    // was 41 letters and showed its dollars (E2B, robot, 2026-11-04). "$5-10$" stays money.
    (/^[\d\s.,+\-−×*·/=<>()]+$/.test(b) && /[+×*·=<>]/.test(b) && /\d/.test(b)) ||
    // A ratio: "$1:2:1$" (same run).
    /^\d+(\s*:\s*\d+)+$/.test(b) ||
    // A list of short symbols: "$YY, Yy, Yy$" (E2B, robot, 2026-11-05).
    /^[A-Za-z][A-Za-z0-9_^{}']{0,3}(\s*,\s*[A-Za-z][A-Za-z0-9_^{}']{0,3})+$/.test(b) ||
    // "$n-1$", "$a/b$". A letter is needed: "$5-10$" is money, and so is "$5m-10m$".
    (/[-/]/.test(b) && /[A-Za-z]/.test(b) && !/^\d[\d.,]*[A-Za-z]*\s*[-/]\s*\d[\d.,]*[A-Za-z]*$/.test(b) && !hasWord(b) && b.length <= 40) ||
    // Function notation: "$f(x)$", "$P(A|B)$", "$[0, 1]$".
    (/[()[\]|]/.test(b) && !hasWord(b) && b.length <= 16)
  );
}

// Longer than 200 characters only with LaTeX commands in it: E2B's
// "$y = \left(-\frac{4}{3}\right)^3 + … \approx 1.185$" ran to 230 and showed
// as typed (2026-10-30). A second pass, after the short ones are maths, so a
// price before a formula cannot pair with it (review, 2026-10-30).
const ELEMENTS = new Set("H He Li Be B C N O F Ne Na Mg Al Si P S Cl Ar K Ca Sc Ti V Cr Mn Fe Co Ni Cu Zn Ga Ge As Se Br Kr Rb Sr Y Zr Nb Mo Tc Ru Rh Pd Ag Cd In Sn Sb Te I Xe Cs Ba La Ce Pr Nd Pm Sm Eu Gd Tb Dy Ho Er Tm Yb Lu Hf Ta W Re Os Ir Pt Au Hg Tl Pb Bi Po At Rn Fr Ra Ac Th Pa U Np Pu Am Cm Bk Cf Es Fm Md No Lr Rf Db Sg Bh Hs Mt Ds Rg Cn Nh Fl Mc Lv Ts Og".split(" "));

/** A chemical formula stands upright, as chemists write it: "$NH_3$" and "$NO_2^-$"
 *  were drawn in italics like algebra (Qwen, robot 2026-11-03). Only real element
 *  symbols with a number or a charge: "$AB$" and "$x_1$" stay as they are. */
export function chemistryUpright(body: string): string {
  const b = body.trim();
  const m = b.match(/^((?:[A-Z][a-z]?(?:_\{?\d+\}?)?)+)(\^\{?\d*[+-]\}?)?$/);
  if (!m || !/[_^]/.test(b)) return b;
  const symbols = m[1].match(/[A-Z][a-z]?/g) ?? [];
  if (!symbols.every((s) => ELEMENTS.has(s))) return b;
  if (symbols.length < 2 && !m[2] && !/^(H|N|O|Cl|F|Br|I)_\{?[23]\}?$/.test(b)) return b;
  return `\\mathrm{${b}}`;
}

/** Maths that opens with a dollar sign: "$\$640 - \$250 = \$390$" is a sum of prices, and "$\$510$" only a price. Both
 *  showed every "$". */
export function pricesInMaths(text: string): string {
  return text.replace(/(?<![\\$])\$(\\\$\d(?:[^$\n\\]|\\.)*)\$(?![$\d])/g, (_m, body: string) =>
    /^\\\$[\d.,]+$/.test(body) ? body : `$$${body}$$`,
  );
}

export function promoteInlineMath(text: string): string {
  return text
    // Digits already written with their own subscripts are text: "$1001₂$" showed its
    // dollars (E2B, robot, 2026-11-04), and the subscript reads as it is.
    .replace(/(?<![\\$])\$([\d.,A-Fa-f]+[₀-₉]+)\$(?!\$)/g, "$1")
    // A number with a space between its thousands keeps the space, which maths would drop: "$12 756$" showed its dollars.
    .replace(/(?<![\\$])\$(-?\d{1,3}(?:[ \u00a0\u202f]\d{3})+(?:[.,]\d+)?)\$(?![$\d])/g, "$1")
    // A "$" right before a digit opens a price and closes nothing: "| $68.40 | $820.80 |" showed "$$68.40".
    // An escaped dollar is a dollar: engines write "\\$3 y \\$15", and its backslash
    // read as LaTeX showed "$$3 y $$15" (E2B, robot, 2026-11-02).
    .replace(/(?<![\\$])\$((?:[^$\n\\]|\\.){1,200})\$(?![$\d])/g, (whole, body: string) =>
      looksLikeInlineMath(body.split("\\$").join("")) ? `$$${chemistryUpright(body)}$$` : whole,
    )
    .replace(/(?<![\\$])\$([^$\n]{201,600})\$(?![$\d])/g, (whole, body: string) =>
      !body.endsWith("\\") && /\\[A-Za-z]{2,}/.test(body) && looksLikeInlineMath(body) ? `$$${body.trim()}$$` : whole,
    );
}

// Bold with a space inside its stars is not bold to Markdown: "** chamber
// Debate and Vote**" showed its stars (Mellum, 2026-10-24). Only where the
// stars open a line or a list item: mid-line, "** and **" is the gap between
// two bold words.
export function tidyBold(text: string): string {
  return text.replace(/^([ \t]*(?:[-*+]|\d+[.)])?[ \t]*)\*\*[ \t]+([^*\n]+?)[ \t]*\*\*/gm, "$1**$2**");
}

function tidyProse(text: string): string {
  return ruleOnItsOwnLine(promoteInlineMath(tidyBold(htmlTablesAsMarkdown(text))));
}

/** The rule a sentence introduces gets its own line, centred and full size, as a textbook
 *  sets it: "you must use the Chain Rule: d/dx[f(g(x))] = f'(g(x)) · g'(x)" was squeezed
 *  into the line, the d/dx tiny and "· g'(x)" broken onto the next line (Hector,
 *  2026-11-04). Only a formula with "=" that ends a sentence after a colon; never in a
 *  list, a table or a heading. */
export function ruleOnItsOwnLine(text: string): string {
  return text.replace(/^([^\n|#][^\n|]*?:)[ \t]*\$\$([^\n$]{12,}?)\$\$[ \t]*([.,;]?)[ \t]*$/gm, (whole, lead: string, body: string) => {
    // Formulas earlier in the sentence are fine ("the derivative of (3x²+1)⁴, use the Chain
    // Rule:"), but the colon must be outside them, and the sentence must have words.
    const closed = (lead.match(/\$\$/g)?.length ?? 0) % 2 === 0;
    const words = /[A-Za-zÀ-ÿ]{3,}/.test(lead.replace(/\$\$[^$]*\$\$/g, ""));
    return closed && words && /=/.test(body) && !/^\s*(?:[-*+]|\d+[.)])\s/.test(lead) ? `${lead}\n\n${displayBlock(contentIndent(lead), body)}\n` : whole;
  });
}

// Apply a transform only to prose: never inside fenced or inline code, and
// never inside $$…$$.
//
// Display maths has to be excluded explicitly. Without it the inner half of
// `$$\text{Sugar} \rightarrow \text{Ethanol}$$` matched as inline maths and came
// out as `$Sugar → Ethanol$` — a real equation demoted to text with stray dollar
// signs, which is the very thing being fixed here. Caught by running this over
// the bread essay from 2026-09-17.
export function outsideCode(text: string, transform: (part: string) => string): string {
  return text
    .split(/(```[\s\S]*?```|`[^`\n]*`|\$\$[\s\S]*?\$\$)/g)
    .map((part) => (part.startsWith("`") || part.startsWith("$$") ? part : transform(part)))
    .join("");
}

/** For copying and reading aloud: a space where the chat draws a "<br>" as a line break. */
export function withoutLineBreakTags(text: string): string {
  return outsideCode(text, (part) => part.replace(/[ \t]*<br\s*\/?>[ \t]*/gi, " "));
}

function linkLabel(children: ReactNode): string {
  return Children.toArray(children)
    .map((child) => (typeof child === "string" || typeof child === "number" ? String(child) : ""))
    .join("");
}

function MarkdownLink({
  children,
  className,
  ...props
}: ComponentPropsWithoutRef<"a">) {
  const number = citationNumber(linkLabel(children));
  return (
    <a
      {...props}
      className={`${className ?? ""}${number !== null ? " gc-citation-link" : ""}`.trim()}
      target="_blank"
      rel="noreferrer noopener"
      aria-label={number !== null ? t("Open source {number}", { number }) : props["aria-label"]}
      title={number !== null ? t("Open source {number}", { number }) : props.title}
    >
      {number !== null ? number : children}
    </a>
  );
}

function MarkdownImage({ src, alt, ...props }: ComponentPropsWithoutRef<"img">) {
  if (!isWebImage(src)) return <img src={src} alt={alt} {...props} />;
  return <MarkdownLink href={src}>{`🖼 ${alt?.trim() || t("Picture")}`}</MarkdownLink>;
}

/** A code box with a copy button at its top right, as chat apps have: copying code
 *  out of a reply meant selecting it by hand (Hector, 2026-11-05). */
function CodeBlock({ node: _node, children, ...props }: ComponentPropsWithoutRef<"pre"> & { node?: unknown }) {
  const box = useRef<HTMLPreElement>(null);
  const [copied, setCopied] = useState(false);
  return (
    <div className="gc-code-block">
      <pre ref={box} {...props}>{children}</pre>
      <button
        type="button"
        className={`gc-code-copy${copied ? " is-copied" : ""}`}
        title={copied ? t("Copied") : t("Copy")}
        aria-label={copied ? t("Copied") : t("Copy")}
        onClick={() => {
          const text = box.current?.innerText ?? "";
          navigator.clipboard?.writeText(text.replace(/\n$/, "")).then(() => {
            setCopied(true);
            setTimeout(() => setCopied(false), 1500);
          });
        }}
      >
        {copied ? (
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <path d="M5 13l4 4L19 7" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        ) : (
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" aria-hidden="true">
            <rect x="9" y="9" width="11" height="11" rx="2" stroke="currentColor" strokeWidth="1.8" />
            <path d="M5 15V6a2 2 0 012-2h9" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
          </svg>
        )}
      </button>
    </div>
  );
}

function SourceCard({ source }: { source: ChatSource }) {
  return (
    <a
      href={source.url}
      target="_blank"
      rel="noreferrer noopener"
      className="gc-source-card"
      aria-label={t("Open source {number}: {title}", { number: source.index, title: source.title })}
      title={source.title}
    >
      <span className="gc-source-number" aria-hidden="true">{source.index}</span>
      <span className="gc-source-copy">
        <span className="gc-source-title">{source.title}</span>
        <span className="gc-source-host">{source.hostname}</span>
      </span>
      <svg className="gc-source-arrow" width="13" height="13" viewBox="0 0 24 24" fill="none" aria-hidden="true">
        <path d="M9 6h9v9M18 6l-9.5 9.5" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
    </a>
  );
}

function SourcesPanel({ sources }: { sources: ChatSource[] }) {
  if (sources.length === 0) return null;
  return (
    <section className="gc-sources" aria-label={`${sources.length} ${sources.length === 1 ? "source" : "sources"}`}>
      <div className="gc-sources-heading">
        <span>{t("Sources")}</span>
        <span className="gc-sources-count">{sources.length}</span>
      </div>
      <div className="gc-sources-grid">
        {sources.map((source) => <SourceCard key={`${source.index}-${source.url}`} source={source} />)}
      </div>
    </section>
  );
}

/// Renders assistant markdown the way a chat client should: GFM tables, lists,
/// headings, code, and KaTeX math. Styling lives in the `.gc-md` block in
/// styles/index.css so it tracks the app's design tokens. Raw HTML is NOT
/// enabled (no rehype-raw), so model output can't inject markup.
// Single-dollar inline math is OFF.
//
// remark-math treats $...$ as an equation by default, so a reply mentioning
// two amounts — "data brokers earn $200 billion" and "worth $1,200 a year" —
// had everything between them parsed as LaTeX and rendered as a column of
// broken characters. Observed in a real session; the text was unreadable.
//
// Money appears in ordinary conversation far more often than inline algebra
// does, and the failure is total rather than cosmetic. Display math still works
// with $$...$$, which is what the model emits for anything it actually intends
// as an equation.
const MATH_OPTIONS = { singleDollarTextMath: false };

const SVG_PICTURE = "data:image/svg+xml;base64,";

/// A drawing an engine wrote as SVG code is shown as the drawing, not as code to copy:
/// Qwen answered "neuron pic w labels" with 200 lines of <path> (robot, 2026-11-02).
/// Only a fence that holds one whole <svg>, and shown as a picture, so nothing in it runs.
export function svgCodeAsPicture(content: string): string {
  return content.replace(/```[ \t]*(?:svg|xml|html)?[ \t]*\r?\n\s*(<svg\b[\s\S]*?<\/svg>)\s*\r?\n```/gi, (_whole, svg: string) => {
    const named = /\sxmlns=/.test(svg.slice(0, svg.indexOf(">"))) ? svg : svg.replace(/^<svg\b/i, '<svg xmlns="http://www.w3.org/2000/svg"');
    const bytes = new TextEncoder().encode(named);
    let binary = "";
    bytes.forEach((byte) => (binary += String.fromCharCode(byte)));
    return `![](${SVG_PICTURE}${btoa(binary)})`;
  });
}

const keepSvgPictures = (url: string) => (url.startsWith(SVG_PICTURE) ? url : defaultUrlTransform(url));

/** An equation wider than the column is drawn smaller until it fits, down to two thirds:
 *  "f(3) = (3)^2 - 6(3) + 5 = 9 - 18 + 5 = -4" hid its result behind a scroll bar (review
 *  of the robot's answers, 2026-11-04). Past that it scrolls, as before. */
function useEquationsThatFit(content: string) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    ref.current?.querySelectorAll<HTMLElement>(".katex-display").forEach((display) => {
      const katex = display.querySelector<HTMLElement>(".katex");
      if (!katex) return;
      katex.style.fontSize = "";
      if (display.scrollWidth > display.clientWidth + 1 && display.clientWidth > 0) {
        const size = parseFloat(getComputedStyle(katex).fontSize);
        katex.style.fontSize = `${size * Math.max(0.65, (display.clientWidth - 2) / display.scrollWidth)}px`;
      }
    });
  }, [content]);
  return ref;
}

/** What an answer's text goes through before it is Markdown, its code left alone. */
const readied = (text: string) => outsideCode(normalizeMath(outsideCode(text, pricesInMaths)), (part) => tidyProse(lineBreakLinesEmptied(part)));

export function Markdown(props: { content: string; svgPictures?: boolean }) {
  return (
    <PlainIfItFails text={props.content}>
      <MarkdownText {...props} />
    </PlainIfItFails>
  );
}

function MarkdownText({ content, svgPictures = false }: { content: string; svgPictures?: boolean }) {
  // Chat replies only: in the Code tab SVG code is what was asked for.
  const parsed = parseSourceFooter(readied(svgPictures ? svgCodeAsPicture(content) : content));
  const fitted = useEquationsThatFit(content);
  return (
    <div className="gc-md" ref={fitted}>
      <ReactMarkdown
        remarkPlugins={[remarkGfm, remarkBreaks, lineBreakTags, [remarkMath, MATH_OPTIONS]]}
        rehypePlugins={[rehypeKatex]}
        urlTransform={keepSvgPictures}
        components={{
          // Open links in the system browser, never navigate the app shell.
          a: ({ node: _node, ...props }) => <MarkdownLink {...props} />,
          img: ({ node: _node, ...props }) => <MarkdownImage {...props} />,
          pre: (props) => <CodeBlock {...props} />,
        }}
      >
        {parsed.body}
      </ReactMarkdown>
      <SourcesPanel sources={parsed.sources} />
    </div>
  );
}

/// Inline variant for short artifact fields (flashcard fronts/backs, quiz
/// questions/choices, table cells …). Same KaTeX + GFM pipeline as `Markdown`,
/// but the block paragraph is unwrapped so a formula renders inline instead of
/// showing raw "$\text{CO}_2$" — and without forcing block layout into tight
/// spaces. One renderer so math never appears raw anywhere in the app.
export function InlineMarkdown({ content }: { content: string }) {
  return (
    <PlainIfItFails text={content} inline>
      <InlineMarkdownText content={content} />
    </PlainIfItFails>
  );
}

function InlineMarkdownText({ content }: { content: string }) {
  return (
    <ReactMarkdown
      remarkPlugins={[remarkGfm, remarkBreaks, lineBreakTags, [remarkMath, MATH_OPTIONS]]}
      rehypePlugins={[rehypeKatex]}
      components={{
        p: ({ node: _node, ...props }) => <span {...props} />,
        a: ({ node: _node, ...props }) => <MarkdownLink {...props} />,
        img: ({ node: _node, ...props }) => <MarkdownImage {...props} />,
      }}
    >
      {readied(content)}
    </ReactMarkdown>
  );
}
