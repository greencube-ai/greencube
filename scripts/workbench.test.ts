import assert from "node:assert/strict";
import test from "node:test";
import { automationDueAt, nextAutomationRunAt } from "../src/workbench/automationSchedule";
import { editAutomation, retainRuns, withoutAgent } from "../src/workbench/stateTransitions";
import type { WorkbenchAutomation, WorkbenchRun, WorkbenchState } from "../src/workbench/types";
import { RELEASE_FEATURES, sectionShipped } from "../src/releaseScope";
import { asksForPlanOnly, asksToGoAhead } from "../src/lib/codeIntent";
import { nameFromPrompt } from "../src/code/vibeProjects";

// Until 2026-09-22 phoneAgents gated nothing: Settings opened the Telegram and
// WhatsApp screen in a build that had switched it off.
test("a section switched off by its flag cannot be opened by any route", () => {
  const off = { workbenchAgents: true, automations: false, phoneAgents: false, images: false };
  assert.equal(sectionShipped("agents", off), false);
  assert.equal(sectionShipped("automations", off), false);
  assert.equal(sectionShipped("code", off), true);
  assert.equal(sectionShipped("chat", off), true);

  // The workbench switch still closes all three at once.
  const noWorkbench = { workbenchAgents: false, automations: true, phoneAgents: true, images: true };
  for (const section of ["code", "automations", "agents"]) {
    assert.equal(sectionShipped(section, noWorkbench), false, section);
  }

  // And the shipped build agrees with its own flags.
  assert.equal(sectionShipped("agents"), RELEASE_FEATURES.phoneAgents && RELEASE_FEATURES.workbenchAgents);
});

const start = new Date(2026, 8, 7, 8).getTime();
const hour = 3_600_000;
const automation: WorkbenchAutomation = {
  id: "task", name: "Report", description: "", category: "custom", agentId: null,
  output: "chat", deliveryAgentId: null, prompt: "Summarize notes", trigger: "daily",
  schedule: "09:00", enabled: true, createdAt: start, updatedAt: start,
  lastRunAt: null, scheduleCursorAt: null, runCount: 0,
};

test("daily schedule catches up once and does not replay consumed occurrences", () => {
  const now = new Date(2026, 8, 10, 12).getTime();
  const due = new Date(2026, 8, 10, 9).getTime();
  assert.equal(automationDueAt(automation, now), due);
  assert.equal(automationDueAt({ ...automation, scheduleCursorAt: due }, now), null);
  assert.equal(nextAutomationRunAt({ ...automation, lastRunAt: now }, now), new Date(2026, 8, 11, 9).getTime());
});

test("weekly schedule and paused/manual workflows respect their trigger", () => {
  assert.equal(automationDueAt({ ...automation, trigger: "weekly", schedule: "Monday|09:00" }, start + hour), start + hour);
  assert.equal(automationDueAt({ ...automation, enabled: false }, start + 2 * hour), null);
  assert.equal(nextAutomationRunAt({ ...automation, trigger: "manual" }, start + 2 * hour), null);
});

test("a completed one-time automation can be rescheduled without losing run history", () => {
  const completed = { ...automation, trigger: "once" as const, schedule: new Date(start + hour).toISOString(),
    lastRunAt: start + hour, scheduleCursorAt: start + hour, runCount: 4, enabled: false };
  const updated = editAutomation(completed, { ...completed, enabled: true,
    schedule: new Date(start + 3 * hour).toISOString() }, start + 2 * hour);
  assert.equal(updated.lastRunAt, null);
  assert.equal(updated.runCount, 4);
  assert.equal(automationDueAt(updated, start + 3 * hour), start + 3 * hour);
  assert.equal(automationDueAt(updated, start + 2 * hour), null);
});

test("changing schedule starts from the edit, but editing a name preserves its cursor", () => {
  const current = { ...automation, lastRunAt: start + hour, scheduleCursorAt: start + hour };
  assert.equal(editAutomation(current, { ...current, name: "New name" }, start + 2 * hour).lastRunAt, start + hour);
  const updated = editAutomation(current, { ...current, trigger: "interval", schedule: "60" }, start + 2 * hour);
  assert.equal(nextAutomationRunAt(updated, start + 2 * hour), start + 3 * hour);
});

test("deleting an agent pauses dependent workflows and clears both references", () => {
  const unrelated = { ...automation, id: "other" };
  const state: WorkbenchState = { version: 1, agents: [], runs: [], codeProjectFolder: null,
    codeActiveFileName: null, codeRecentFolders: [], automations: [
      { ...automation, agentId: "removed", deliveryAgentId: "removed" },
      { ...automation, id: "delivery", deliveryAgentId: "removed" }, unrelated,
    ] };
  const next = withoutAgent(state, "removed");
  for (const item of next.automations.slice(0, 2)) {
    assert.equal(item.agentId, null);
    assert.equal(item.deliveryAgentId, null);
    assert.equal(item.enabled, false);
  }
  assert.equal(next.automations[2], unrelated);
  assert.equal(state.automations[0].enabled, true);
});

test("history retention never drops active runs behind newer completed work", () => {
  const run = (id: string, status: WorkbenchRun["status"]) => ({ id, status } as WorkbenchRun);
  const runs = [run("new", "completed"), run("old", "failed"), run("queued", "queued"), run("running", "running")];
  assert.deepEqual(retainRuns(runs, 1).map((item) => item.id), ["new", "queued", "running"]);
  assert.deepEqual(retainRuns(runs.map((item) => ({ ...item, status: "completed" })), 1).map((item) => item.id), ["new"]);
});

// Hector, 2026-09-27: in Auto mode "don't do anything, I want a plan" must plan,
// and after a plan "go ahead" must build it — without touching the switch.
test("a request for a plan is understood, in English and Spanish", () => {
  for (const text of [
    "dont do anything i want a plan",
    "Just a plan please",
    "make me a plan first for a to-do app",
    "Before you build it, what's your plan?",
    "no hagas nada, solo un plan",
    "hazme un plan para una web de mi panadería",
  ]) {
    assert.equal(asksForPlanOnly(text), true, text);
  }
  for (const text of ["build me a pong game", "plan my week in a calendar app", "add a pause button"]) {
    assert.equal(asksForPlanOnly(text), false, text);
  }
});

test("a go-ahead after a plan is understood, and a change to the plan is not", () => {
  for (const text of ["go ahead", "ok do it", "Build it!", "yes", "hazlo", "vale, adelante", "looks good"]) {
    assert.equal(asksToGoAhead(text), true, text);
  }
  for (const text of ["go ahead but make the ball faster and add sounds", "no", "change step 2"]) {
    assert.equal(asksToGoAhead(text), false, text);
  }
});

test("a Code project is named after its request, never after a greeting", () => {
  assert.equal(nameFromPrompt("hello"), "New project");
  assert.equal(nameFromPrompt("can you make me a website for my bakery"), "Website for my bakery");
  assert.equal(nameFromPrompt("hazme un juego de pong en html"), "Juego de pong en html");
});
