export interface HardwareProfile {
  total_ram_gb: number;
  available_ram_gb: number;
  usable_ram_gb: number;
  gpu_vram_gb: number;
  gpu_count?: number;
  gpu_acceleration_enabled: boolean;
  cpu_threads: number;
  has_battery: boolean;
  is_laptop_likely: boolean;
  on_battery_power: boolean;
  recommended_model_id: string;
  recommended_model_name: string;
  recommendation_reason: string;
  /** True where BOTH engines are defensible, so the user picks rather than us. */
  should_choose_engine: boolean;
  /** Catalog ids of setup's Quick and All-rounder engines, from the recommender. */
  fast_engine_id: string;
  full_engine_id: string;
  /** Hardware-fitted Everyday (Chat/Vision/Study) and Coding model picks, plus machine class. */
  everyday_model_id: string;
  coding_model_id: string;
  machine_class: string;
  cpu_fast_moe_id?: string | null;
}

export interface ModelStatus {
  id: string;
  name: string;
  /** Short label for tight UI; `name` includes the download size. */
  display_name: string;
  /** One plain line for the picker: what it's good at, what it costs you. */
  blurb: string;
  filename: string;
  size_bytes: number;
  min_ram_gb: number;
  min_vram_gb: number;
  recommended: boolean;
  downloaded: boolean;
  path: string;
  coding_specialist: boolean;
  agent_coding: boolean;
  vision_captioner: boolean;
  /** Screen-reading model for computer use — never a chat choice. */
  vision_action: boolean;
  native_vision: boolean;
  /** Downloaded, claims vision, but the projector file is missing. */
  vision_incomplete: boolean;
  mmproj_size_bytes: number;
  /** This machine can run it, counting graphics card and memory together. */
  runs_here: boolean;
  /** Runs, but too big for the card alone, so part is on the processor. */
  runs_partly_on_processor: boolean;
  /** Mostly asleep per word — big ones stay quick on a modest card. */
  mixture_of_experts: boolean;
  /** Installed via an older/legacy quant; a verified newer replacement is available. */
  upgrade_available?: boolean;
  privacy_mode: "on-device";
  license: string;
  governance: "greencube-direct" | "meta-policy" | "commercial-threshold";
}

export interface ModelInfo {
  model_name: string;
  model_path: string;
  reasoning_model_name: string;
  reasoning_model_path: string;
  coding_model_name: string;
  coding_model_path: string;
  context_size: number;
  total_ram_gb: number;
}

export interface DownloadComplete {
  model_id: string;
  path: string;
}

export interface DownloadError {
  model_id: string;
  error: string;
}

export interface Memory {
  id: number;
  memory_type: string;
  topic: string;
  content: string;
  canonical_key?: string | null;
  source: string;
  created_at: number;
  updated_at: number;
  support_count?: number;
  last_reinforced_at?: number;
  provenance?: string;
  review_status?: string;
  previous_content?: string | null;
  previous_updated_at?: number | null;
  folder_path?: string | null;
}

export interface FileMemoryContent {
  filename: string;
  content: string;
  truncated: boolean;
}

export interface ObsidianSyncStatus {
  connected: boolean;
  vault_path: string | null;
  note_count: number;
  last_synced_at: number | null;
  auto_sync_active: boolean;
}

export interface ObsidianSyncResult {
  vault_path: string;
  imported_notes: number;
  removed_notes: number;
  memories_written: number;
  last_synced_at: number;
  auto_sync_active: boolean;
}

export interface GoogleWorkspaceStatus {
  client_id_configured: boolean;
  client_secret_configured: boolean;
  access_token_configured: boolean;
  refresh_token_configured: boolean;
  access_token_expires_at: number | null;
  account_email: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  last_token_refresh_at: number | null;
  gmail_ready: boolean;
  calendar_ready: boolean;
  places_api_key_configured: boolean;
  places_ready: boolean;
}

export interface Microsoft365Status {
  tenant_id_configured: boolean;
  client_id_configured: boolean;
  access_token_configured: boolean;
  refresh_token_configured: boolean;
  access_token_expires_at: number | null;
  account_email: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  last_token_refresh_at: number | null;
  mail_ready: boolean;
  calendar_ready: boolean;
}

export interface GitHubStatus {
  client_id_configured: boolean;
  client_secret_configured: boolean;
  access_token_configured: boolean;
  account_login: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  repo_ready: boolean;
  issue_ready: boolean;
}

export interface NotionStatus {
  client_id_configured: boolean;
  client_secret_configured: boolean;
  access_token_configured: boolean;
  refresh_token_configured: boolean;
  workspace_name: string | null;
  workspace_id: string | null;
  account_name: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  last_token_refresh_at: number | null;
  search_ready: boolean;
  page_create_ready: boolean;
}

export interface DropboxStatus {
  client_id_configured: boolean;
  client_secret_configured: boolean;
  access_token_configured: boolean;
  refresh_token_configured: boolean;
  account_email: string | null;
  account_name: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  last_token_refresh_at: number | null;
  file_list_ready: boolean;
  upload_ready: boolean;
}

export interface SlackStatus {
  client_id_configured: boolean;
  client_secret_configured: boolean;
  signing_secret_configured: boolean;
  bot_token_configured: boolean;
  workspace_name: string | null;
  team_id: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  message_ready: boolean;
  channel_lookup_ready: boolean;
}

export interface GoogleWorkspaceOAuthStartResult {
  auth_url: string;
  redirect_uri: string;
  expires_in_seconds: number;
  browser_opened: boolean;
  browser_open_error: string | null;
}

export interface GoogleWorkspaceOAuthFlowStatus {
  active: boolean;
  stage: string;
  auth_url: string | null;
  redirect_uri: string | null;
  account_email: string | null;
  error: string | null;
  started_at: number | null;
}

export interface Microsoft365OAuthStartResult {
  auth_url: string;
  redirect_uri: string;
  expires_in_seconds: number;
  browser_opened: boolean;
  browser_open_error: string | null;
}

export interface Microsoft365OAuthFlowStatus {
  active: boolean;
  stage: string;
  auth_url: string | null;
  redirect_uri: string | null;
  account_email: string | null;
  error: string | null;
  started_at: number | null;
}

export interface NotionOAuthStartResult {
  auth_url: string;
  redirect_uri: string;
  expires_in_seconds: number;
  browser_opened: boolean;
  browser_open_error: string | null;
}

export interface NotionOAuthFlowStatus {
  active: boolean;
  stage: string;
  auth_url: string | null;
  redirect_uri: string | null;
  account_name: string | null;
  workspace_name: string | null;
  error: string | null;
  started_at: number | null;
}

export interface DropboxOAuthStartResult {
  auth_url: string;
  redirect_uri: string;
  expires_in_seconds: number;
  browser_opened: boolean;
  browser_open_error: string | null;
}

export interface DropboxOAuthFlowStatus {
  active: boolean;
  stage: string;
  auth_url: string | null;
  redirect_uri: string | null;
  account_email: string | null;
  account_name: string | null;
  error: string | null;
  started_at: number | null;
}

export interface GitHubDeviceFlowStartResult {
  verification_uri: string;
  user_code: string;
  auth_url: string;
  expires_in_seconds: number;
  browser_opened: boolean;
  browser_open_error: string | null;
}

export interface GitHubDeviceFlowStatus {
  active: boolean;
  stage: string;
  verification_uri: string | null;
  user_code: string | null;
  auth_url: string | null;
  account_login: string | null;
  error: string | null;
  started_at: number | null;
}

export interface AppIntegrationStatus {
  id: string;
  title: string;
  category: string;
  status: string;
  auth_kind: string;
  summary: string;
  detail: string;
  connected_account: string | null;
  remembered_on_device: boolean;
  requires_owner_setup: boolean;
  owner_setup_complete: boolean;
  user_sign_in_required: boolean;
  owner_setup_fields: AppIntegrationSetupField[];
  supported_actions: string[];
}

export interface AppIntegrationSetupField {
  key: string;
  label: string;
  required: boolean;
  secret: boolean;
  placeholder: string;
}

export interface ObsidianNote {
  relative_path: string;
  title: string;
  cleaned_text: string;
  file_updated_at: number;
  imported_at: number;
}

export interface BenchmarkResult {
  timestamp: number;
  app_version: string;
  os: string;
  arch: string;
  total_ram_gb: number;
  available_ram_gb: number;
  gpu_vram_gb: number;
  cpu_threads: number;
  has_battery: boolean;
  is_laptop_likely: boolean;
  selected_model_id: string;
  selected_model_name: string;
  acceleration_mode: string;
  model_load_ms: number | null;
  tokenize_ms: number | null;
  prefill_tokens: number | null;
  prefill_ms: number | null;
  prefill_tok_per_sec: number | null;
  decode_tokens: number | null;
  decode_ms: number | null;
  decode_tok_per_sec: number | null;
  /**
   * Writing speed with the graphics card left out, measured straight after the
   * main pass. Only present when the main pass used a card.
   */
  cpu_only_decode_tok_per_sec: number | null;
  /**
   * Which way round won, in plain words: "graphics card" or "processor".
   * Added to the Rust struct by the per-machine Vulkan A/B and never mirrored
   * here, so the frontend could not read either of them.
   */
  faster_on: string | null;
  context_size: number;
  error: string | null;
}

export interface OperatorBrowserLink {
  label: string;
  href: string;
}

export interface OperatorBrowserPageSnapshot {
  requested_url: string;
  final_url: string;
  title: string;
  content_preview: string;
  links: OperatorBrowserLink[];
}

export interface OperatorBrowserWebSearchItem {
  title: string;
  url: string;
  snippet: string;
}

export interface OperatorBrowserWebSearchTraceStep {
  stage: string;
  provider: string;
  query: string;
  requested_url: string;
  final_url: string;
  success: boolean;
  result_count: number;
  note: string;
}

export interface OperatorBrowserWebSearchResult {
  query: string;
  search_url: string;
  final_url: string;
  result_count: number;
  results: OperatorBrowserWebSearchItem[];
  note: string;
  trace: OperatorBrowserWebSearchTraceStep[];
}

export interface LiveSearchEvalCaseResult {
  prompt: string;
  category: string;
  answer: string;
  outcome: string;
  passed: boolean;
  latency_ms: number;
  note: string;
}

export interface LiveSearchEvalSummary {
  total: number;
  passed: number;
  failed: number;
  concrete_answers: number;
  clean_abstains: number;
  wrong_or_junk: number;
  pass_rate: number;
  wrong_rate: number;
  average_latency_ms: number;
  launch_ready: boolean;
  cases: LiveSearchEvalCaseResult[];
}

export interface OperatorBrowserCdpTarget {
  id: string;
  kind: string;
  title: string;
  url: string;
  favicon_url: string;
  attached: boolean;
  web_socket_debugger_url: string;
}

export interface OperatorBrowserCdpCandidate {
  endpoint: string;
  reachable: boolean;
  browser: string;
  protocol_version: string;
  user_agent: string;
  page_target_count: number;
  error: string;
}

export interface OperatorBrowserCdpProbeResult {
  requested_endpoint: string;
  resolved_endpoint: string;
  reachable: boolean;
  browser: string;
  protocol_version: string;
  user_agent: string;
  browser_web_socket_debugger_url: string;
  targets: OperatorBrowserCdpTarget[];
  candidates: OperatorBrowserCdpCandidate[];
  guidance: string;
}

export interface OperatorBrowserCdpTargetSnapshot {
  endpoint: string;
  target: OperatorBrowserCdpTarget;
  snapshot: OperatorBrowserPageSnapshot | null;
  note: string;
}

export interface OperatorBrowserCdpSessionInfo {
  session_id: string;
  saved_session_id: string;
  endpoint: string;
  target: OperatorBrowserCdpTarget;
  commands_sent: number;
}

export interface OperatorBrowserCdpSavedSession {
  saved_session_id: string;
  endpoint: string;
  target: OperatorBrowserCdpTarget;
  updated_at: number;
}

export interface OperatorBrowserCdpSessionDomSnapshot {
  session_id: string;
  endpoint: string;
  target: OperatorBrowserCdpTarget;
  ready_state: string;
  snapshot: OperatorBrowserPageSnapshot;
}

export interface OperatorBrowserCdpSessionScreenshot {
  session_id: string;
  endpoint: string;
  target: OperatorBrowserCdpTarget;
  mime_type: string;
  data_base64: string;
}

export interface OperatorBrowserCdpSelectorWaitResult {
  session_id: string;
  selector: string;
  found: boolean;
  tag_name: string;
  text_preview: string;
  count: number;
  elapsed_ms: number;
  attempts: number;
}

export interface OperatorBrowserCdpActionResult {
  session_id: string;
  action: string;
  target: OperatorBrowserCdpTarget;
  url: string;
  title: string;
  ready_state: string;
  selector: string;
  tag_name: string;
  text_preview: string;
  scroll_x: number;
  scroll_y: number;
  note: string;
}

export interface OperatorBrowserCdpHistoryEntry {
  index: number;
  action: string;
  url: string;
  title: string;
  ready_state: string;
  selector: string;
  text_preview: string;
  note: string;
}

export interface OperatorBrowserCdpHistoryResult {
  session_id: string;
  count: number;
  entries: OperatorBrowserCdpHistoryEntry[];
}

export interface OperatorBrowserCdpUrlWaitResult {
  session_id: string;
  expected_url: string;
  match_mode: string;
  matched: boolean;
  current_url: string;
  title: string;
  ready_state: string;
  elapsed_ms: number;
  attempts: number;
}

export interface OperatorBrowserCdpElementCandidate {
  selector: string;
  tag_name: string;
  role: string;
  input_type: string;
  text_preview: string;
  placeholder: string;
  aria_label: string;
  href: string;
  visible: boolean;
  score: number;
}

export interface OperatorBrowserCdpElementDiscoveryResult {
  session_id: string;
  query: string;
  url: string;
  title: string;
  count: number;
  elements: OperatorBrowserCdpElementCandidate[];
}

export interface OperatorBrowserCdpFileUploadResult {
  session_id: string;
  selector: string;
  uploaded_files: string[];
  target: OperatorBrowserCdpTarget;
  url: string;
  title: string;
  ready_state: string;
  note: string;
}

export interface OperatorBrowserCdpLoginFormFillResult {
  session_id: string;
  target: OperatorBrowserCdpTarget;
  url: string;
  title: string;
  ready_state: string;
  username_selector: string;
  password_selector: string;
  submit_selector: string;
  note: string;
}
