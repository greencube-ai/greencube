// What a Code request asks of the build mode, in the words people actually use.
//
// The mode switch (Auto / Manual / Plan) is one more thing to remember, and
// people say what they want instead: "don't change anything, just give me a
// plan" in Auto mode, "ok go ahead" after a plan (Hector, 2026-09-27). The
// request wins; the switch follows it.

function plain(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/[’']/g, "")
    .replace(/[^a-z0-9ñ\s]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

const PLAN_ONLY = [
  /\b(just|only) (a |the )?plan\b/,
  /\bplan (it|this|that) (out|first)\b/,
  /\bplan first\b/,
  /\b(make|give|write|show) (me )?(a |the )?plan\b/,
  /\bwhats? (your|the) plan\b/,
  /\bwhat would (you|the) plan be\b/,
  /\b(dont|do not) (do|change|build|write|touch|code|make|edit) (anything|any|it|nothing|yet)\b/,
  /\bno (code|changes|coding) yet\b/,
  /\bbefore (you )?(build|change|write|code)/,
  /\b(solo|solamente) (un |el )?plan\b/,
  /\bhaz(me)? (un|el) plan\b/,
  /\bdame (un|el) plan\b/,
  /\bno (hagas|cambies|toques|escribas) nada\b/,
  /\bprimero (un|el) plan\b/,
  /\bcual (es|seria) (tu|el) plan\b/,
];

const GO_AHEAD = [
  /^(ok |okay |yes |yeah |sure |si |vale |dale |perfect |great |good |nice |venga )*(go ahead|do it|build it|make it|start|go|proceed|lets go|let s go|looks good|sounds good|ship it|apply it|hazlo|adelante|empieza|construyelo|hazlo ya|dale|venga|vamos)( now| please| por favor| ya)?$/,
  /^(ok|okay|yes|yeah|si|vale|perfect|perfecto)$/,
];

/** "Just give me a plan" — plan, change nothing, whatever mode is set. */
export function asksForPlanOnly(text: string): boolean {
  const words = plain(text);
  return PLAN_ONLY.some((pattern) => pattern.test(words));
}

/** "Go ahead" after a plan: build it. Short on purpose — a longer message is
 *  a change to the plan, not a yes. */
export function asksToGoAhead(text: string): boolean {
  const words = plain(text);
  if (words.split(" ").length > 6) return false;
  return GO_AHEAD.some((pattern) => pattern.test(words));
}

/** The request to send when a plan is approved: the original ask, built now. */
export function buildThePlan(originalRequest: string): string {
  return `${originalRequest}\n\nBuild it now, following the plan you just made.`;
}
