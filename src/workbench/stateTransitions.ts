import type { AutomationDraft, WorkbenchAutomation, WorkbenchRun, WorkbenchState } from "./types";

export function withoutAgent(state: WorkbenchState, id: string): WorkbenchState {
  return {
    ...state,
    agents: state.agents.filter((agent) => agent.id !== id),
    automations: state.automations.map((automation) => {
      if (automation.agentId !== id && automation.deliveryAgentId !== id) return automation;
      return {
        ...automation,
        agentId: automation.agentId === id ? null : automation.agentId,
        deliveryAgentId: automation.deliveryAgentId === id ? null : automation.deliveryAgentId,
        enabled: false,
      };
    }),
  };
}

export function editAutomation(
  automation: WorkbenchAutomation,
  draft: AutomationDraft,
  timestamp: number,
): WorkbenchAutomation {
  const rescheduled = automation.trigger !== draft.trigger || automation.schedule !== draft.schedule;
  return {
    ...automation,
    ...draft,
    updatedAt: timestamp,
    // A finished one-time task can be scheduled again. Run history and counts
    // remain intact, but the old occurrence must not consume the new schedule.
    lastRunAt: rescheduled ? null : automation.lastRunAt,
    scheduleCursorAt: rescheduled ? timestamp : automation.scheduleCursorAt,
  };
}

export function retainRuns(runs: WorkbenchRun[], limit: number): WorkbenchRun[] {
  let finished = 0;
  return runs.filter((run) =>
    run.status === "queued" || run.status === "running" || ++finished <= limit,
  );
}
