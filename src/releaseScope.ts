// The pro-tier branch exposes Workbench and its connected-app dependencies.
// Keep the choice static so a build environment cannot change product scope.
const PRO_WORKSPACE_ENABLED = true;

export const RELEASE_SCOPE = {
  version: "0.1.55",
  platforms: ["windows-x64", "macos-aarch64", "macos-x64"],
  product: "pro-workspace",
  license: "€19.99 one-time, Google/Microsoft or email-code sign-in",
  channel: "public",
} as const;

// What the FIRST release actually shows (decided 2026-09-17: "it's time to stop
// digging the tunnels deeper, it's time to sell"). The code stays; only the way
// in is closed, so any of these comes back by flipping one line rather than by
// merging a branch again.
//
// Automations and phone agents are real but unfinished, and the website already
// calls them "Coming soon". Memory is finished — it just does not need a place
// of its own in the sidebar, so it lives in Settings.
const AUTOMATIONS_IN_THIS_RELEASE = false;
const PHONE_AGENTS_IN_THIS_RELEASE = false;
const MEMORY_HAS_ITS_OWN_SECTION = false;
// Code has one way of working in 0.1.42: Vibecoder ("describe it, GreenCube
// builds it"). Developer mode (your folder, your editor, a terminal, a coding
// agent) is hidden to keep the app small and tested (Hector, 2026-09-30); the
// code stays and this line brings it back.
const DEVELOPER_CODE_IN_THIS_RELEASE = false;
// Off because nothing CAN connect: no installer carries the OAuth client IDs
// (build.rs, NON_CORE_RELEASE_FEATURES_ENABLED). Left on, Settings showed a
// "Connected apps" page saying nothing was configured, and a calendar question
// with Online on opened a "Connect Google" dialog that could never succeed.
// Flip together with CONNECTOR_ACTIONS_READY in commands.rs.
const CONNECTED_APPS_IN_THIS_RELEASE = false;
// Making pictures (Z-Image Turbo, image_gen.rs). The engine is bundled with the
// Windows installer only (tauri.windows.conf.json); a build without it opens a
// tab that says so rather than a broken one.
const IMAGES_IN_THIS_RELEASE = true;

export const RELEASE_FEATURES = {
  integrations: CONNECTED_APPS_IN_THIS_RELEASE,
  workbenchAgents: PRO_WORKSPACE_ENABLED,
  messagingAgents: PRO_WORKSPACE_ENABLED,
  experimentalAutomation: false,
  automations: AUTOMATIONS_IN_THIS_RELEASE,
  phoneAgents: PHONE_AGENTS_IN_THIS_RELEASE,
  memorySection: MEMORY_HAS_ITS_OWN_SECTION,
  developerCode: DEVELOPER_CODE_IN_THIS_RELEASE,
  images: IMAGES_IN_THIS_RELEASE,
} as const;

type SectionFlags = { workbenchAgents: boolean; automations: boolean; phoneAgents: boolean; images: boolean };

/** Whether this build lets anyone open a section, by ANY route. App's
 *  navigateTo asks this, and every way in — sidebar, Settings, Workbench
 *  buttons, the gc-navigate event — goes through navigateTo. Until 2026-09-22
 *  `phoneAgents` and `automations` only hid sidebar entries, and Settings still
 *  opened the Telegram/WhatsApp screen. */
export function sectionShipped(
  section: string,
  features: SectionFlags = RELEASE_FEATURES,
): boolean {
  const workbench = section === "code" || section === "automations" || section === "agents";
  if (workbench && !features.workbenchAgents) return false;
  if (section === "agents" && !features.phoneAgents) return false;
  if (section === "automations" && !features.automations) return false;
  if (section === "images" && !features.images) return false;
  return true;
}
