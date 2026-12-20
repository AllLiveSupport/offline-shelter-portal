export interface LocalModelInfo {
  filename: string;
  size_gb: number;
  is_embedding: boolean;
  recommended_layers: number;
  recommended_ctx: number;
}

export interface AiConfig {
  model: string;
  gpu_layers: number;
  context_size: number;
  threads: number;
  mode: string;
  use_bge_m3: boolean;
  rpc_mode?: 'disabled' | 'connect' | 'host' | string;
  rpc_port?: number;
  rpc_targets?: string;
}

export interface ServiceStates {
  kiwix: boolean;
  argos: boolean;
  rag: boolean;
  ai: boolean;
  ai_ready: boolean;
  ai_log_tail: string;
  active_ai_model: string | null;
  has_mmproj?: boolean;
  active_mmproj_file?: string | null;
  has_whisper?: boolean;
  active_whisper_file?: string | null;
  has_tts?: boolean;
  active_tts_voices?: string[];
  rpc_mode?: string;
  rpc_port?: number;
  rpc_targets?: string[];
}

export interface RuntimeHealth {
  has_kiwix_lin: boolean;
  has_kiwix_win: boolean;
  has_kobold_lin: boolean;
  has_kobold_win: boolean;
  has_python_lin: boolean;
  has_python_win: boolean;
  has_tessdata: boolean;
  has_argos_models: boolean;
  has_web_harita: boolean;
  has_whisper?: boolean;
  has_piper_tts?: boolean;
  has_kiwix_bin: boolean;
  has_kobold_bin: boolean;
  has_python_bin: boolean;
  runtimes_ready: boolean;
  missing_runtime_ids: string[];
  missing_runtime_mb: number;
  kit_tier: string | null;
  kit_lang: string | null;
  kit_inferred: boolean;
  kit_completed: boolean;
  kit_completed_at: number | null;
  missing_kit_ids: string[];
  missing_kit_mb: number;
}

export interface HardwareSummary {
  gpu_name: string;
  vram_mb: number;
  has_vulkan: boolean;
  has_cuda: boolean;
  recommended_mode: string;
  recommended_layers: number;
  arch?: string;
  low_power_sbc?: boolean;
}

export interface LanAuthInfo {
  is_loopback: boolean;
  unlocked: boolean;
  lan_enabled: boolean;
  pin?: string;
}

export interface SystemSnapshot {
  usb_root: string;
  usb_found: boolean;
  marker_present: boolean;
  temp_dir: string;
  lan_ip: string;
  lan_enabled: boolean;
  http_port: number;
  https_port: number;
  lang: 'tr' | 'en';
  window_mode: 'frameless' | 'system';
  auto_start_workers: boolean;
  auto_start_ai: boolean;
  auto_repair_runtimes: boolean;
  extra_archive_roots?: string[];
  a11y_font_scale?: 'normal' | 'large' | 'xlarge' | string;
  a11y_high_contrast?: boolean;
  a11y_tts_assist?: boolean;
  kiosk_enabled?: boolean;
  kiosk_has_pin?: boolean;
  total_ram_gb: number;
  free_ram_gb: number;
  cpu_threads: number;
  disk_total_gb: number;
  disk_free_gb: number;
  zim_count: number;
  pdf_count: number;
  has_vector_pmtiles: boolean;
  has_sat_pmtiles: boolean;
  has_route_graph: boolean;
  has_argos: boolean;
  runtime: RuntimeHealth;
  models: LocalModelInfo[];
  apks: string[];
  personal_vault_files: number;
  hardware?: HardwareSummary;
  services: ServiceStates;
  ai_config: AiConfig;
  power?: PowerStatus;
}

export interface PowerStatus {
  has_battery: boolean;
  on_ac: boolean;
  battery_pct: number | null;
  eco_mode: 'auto' | 'on' | 'off' | string;
  eco_active: boolean;
  eco_threshold_pct: number;
  simulated: boolean;
  paused_services: string[];
}

export interface SelfTestCheck {
  id: string;
  label: string;
  status: 'pass' | 'warn' | 'fail';
  latency_ms: number;
  detail: string;
}

export interface SelfTestResponse {
  ok: boolean;
  passed: number;
  warned: number;
  failed: number;
  total: number;
  elapsed_ms: number;
  checks: SelfTestCheck[];
}

export interface HotspotConfig {
  ssid: string;
  password: string;
  iface?: string | null;
  band: string;
  captive_redirect: boolean;
}

export interface HotspotStatus {
  os: string;
  driver_tool: string;
  supported: boolean;
  ap_mode_capable: boolean;
  interfaces: string[];
  active: boolean;
  active_ssid: string;
  active_ip: string | null;
  hotspot_url: string | null;
  wifi_qr_payload: string;
  portal_qr_payload: string;
  captive_domain: string;
  fallback_reason: string | null;
  troubleshooting_steps: string[];
  simulated: boolean;
}

export interface DriveInfo {
  path: string;
  label: string;
  fs: string;
  win_compat?: 'full' | 'ntfs' | 'fat32_4gb_limit' | 'linux_only' | 'unknown' | string;
  has_linux_launcher?: boolean;
  has_windows_launcher?: boolean;
  total_gb: number;
  free_gb: number;
  removable: boolean;
  has_marker: boolean;
  has_data: boolean;
  is_active: boolean;
}

export interface CatalogItem {
  id: string;
  name: string;
  category: string;
  lang: string;
  media: string;
  rel_path: string;
  url: string;
  torrent_url: string | null;
  size_mb: number;
  description: string;
  tiers: string[];
  downloadable: boolean;
  source_label: string;
  installed: boolean;
  disk_bytes: number;
  installed_on_target?: boolean;
  target_disk_bytes?: number;
  download_method?: string;
}

export interface SmartDownloadPlan {
  target_root: string;
  total_bytes: number;
  free_bytes: number;
  safety_reserve_bytes: number;
  usable_budget_mb: number;
  immediate_ids: string[];
  immediate_mb: number;
  deferred_ids: string[];
  deferred_mb: number;
  already_installed_ids: string[];
  night_mode: boolean;
  updated_at: number;
}

export interface UsbClonePlan {
  ok: boolean;
  source_root: string;
  target_root: string;
  missing_count: number;
  updated_count: number;
  identical_count: number;
  total_copy_bytes: number;
  target_free_bytes: number;
  sufficient_space: boolean;
  preview_items: { rel_path: string; size_bytes: number; reason: string }[];
}

export interface UsbCloneProgress {
  active: boolean;
  done: boolean;
  cancelled: boolean;
  source_root: string;
  target_root: string;
  total_files: number;
  copied_files: number;
  total_bytes: number;
  copied_bytes: number;
  speed_mbps: number;
  current_file: string;
  error?: string | null;
}

export interface DiagnosticsReport {
  ok: boolean;
  generated_at: number;
  usb_root: string;
  usb_fs?: string;
  win_compat?: 'full' | 'ntfs' | 'fat32_4gb_limit' | 'linux_only' | 'unknown' | string;
  has_linux_launcher?: boolean;
  has_windows_launcher?: boolean;
  cross_platform_notes?: string[];
  disk_writable: boolean;
  disk_total_gb: number;
  disk_free_gb: number;
  total_ram_gb: number;
  free_ram_gb: number;
  cpu_threads: number;
  power: PowerStatus;
  thermal_sensors: { zone: string; temp_c: number }[];
  health_score: number;
  total_checked: number;
  passed_count: number;
  corrupt_count: number;
  missing_count: number;
  orphan_count: number;
  orphan_bytes: number;
  orphan_paths: string[];
  missing_repair_ids: string[];
  checks: {
    id: string;
    label: string;
    rel_path: string;
    status: 'ok' | 'missing' | 'corrupt';
    size_bytes: number;
    expected_min_mb: number;
    sha256?: string | null;
    detail: string;
  }[];
  report_sha256: string;
}

export interface MapJournalEntry {
  id: string;
  title: string;
  note: string;
  category: string;
  lat: number;
  lon: number;
  author: string;
  source: string;
  bearing_deg?: number | null;
  compass_method?: string | null;
  photo_data_url?: string | null;
  sketch_data_url?: string | null;
  audio_wav_b64?: string | null;
  created_at: number;
}

export interface CommunityPost {
  id: string;
  sender: string;
  category: string;
  text: string;
  lat?: number | null;
  lon?: number | null;
  photo_data_url?: string | null;
  audio_wav_b64?: string | null;
  promoted_to_field?: boolean;
  created_at: number;
}

export interface DownloadTask {
  id: string;
  name: string;
  rel_path: string;
  url: string;
  torrent_url?: string | null;
  downloaded_bytes: number;
  total_bytes: number;
  status: string;
  speed_mbps: number;
  sha256: string | null;
  error: string | null;
  mirror_note?: string | null;
  download_method?: string;
}

export interface CleanupCandidate {
  id: string;
  label: string;
  rel_path: string;
  size_bytes: number;
  reason: string;
}

export interface LanChatMsg {
  id: number;
  sender: string;
  text: string;
  kind: 'msg' | 'pin' | 'alert';
  lat?: number;
  lon?: number;
  ts: string;
}

export type PageId =
  | 'dashboard'
  | 'disaster_ops'
  | 'setup'
  | 'search_kiwix'
  | 'map'
  | 'ai_rag'
  | 'pdf'
  | 'translate'
  | 'medical_vault'
  | 'vault_explorer'
  | 'ops_journal'
  | 'it_tools'
  | 'lan_mesh'
  | 'android_settings'
  | 'credits'
  | 'kiosk_a11y'
  | 'community_board'
  | 'disk_clone'
  | 'diag_report'
  | 'smart_plan'
  | 'map_journal'
  | 'doc_studio'
  | 'handsfree'
  | 'family_card'
  | 'pills_barcode'
  | 'flora_fungi'
  | 'morse_sos'
  | 'sdr_aprs'
  | 'rf_lab';
