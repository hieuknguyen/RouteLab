export type Protocol = "socks5" | "http_connect";
export interface Proxy {
  id: string;
  name: string;
  protocol: Protocol;
  host: string;
  port: number;
  username: string;
  password?: string;
}
export interface Profile {
  id: string;
  name: string;
  executable: string;
  proxy_id: string;
}
export interface Rule {
  id: string;
  executable: string;
  proxy_id: string;
  enabled: boolean;
  udp: boolean;
}
export interface Config {
  proxies: Proxy[];
  profiles: Profile[];
  rules: Rule[];
  engine_path: string;
  local_proxies: LocalProxy[];
}
export interface LocalProxy {
  id: string;
  name: string;
  port: number;
  proxy_id: string;
}
export interface Snapshot {
  config: Config;
  running: { id: string; pid: number; port: number }[];
  engine_running: boolean;
  browser_ipv6: string[];
  relay_stats: Record<string, { connected: number; failed: number }>;
  engine_error: string | null;
  local_running: string[];
  direct_ports: Record<string, number>;
}
export interface Check {
  ip: string;
  elapsed_ms: number;
}
export interface ProcessIdentity {
  pid: number;
  created_at: string;
  executable: string;
}
export interface RunningApplication extends ProcessIdentity {
  name: string;
  window_titles: string[];
}
export interface ApplicationList {
  applications: RunningApplication[];
  elevated: boolean;
}
export interface ApplicationProxyResult {
  snapshot: Snapshot;
  message: string;
  warning: string | null;
}
export interface UpdateStatus {
  current_version: string;
  phase: "idle" | "checking" | "downloading" | "ready" | "installing" | "up_to_date" | "error";
  version: string | null;
  notes: string | null;
  downloaded: number;
  total: number | null;
  last_checked: number | null;
  error: string | null;
}
export interface EngineSetupStatus {
  phase: "idle" | "checking" | "downloading" | "verifying" | "installing" | "ready" | "restart_required" | "error";
  version: string;
  downloaded: number;
  total: number;
  message: string;
  error: string | null;
  log_path: string | null;
  environment: {
    supported: boolean;
    framework_ready: boolean;
    driver_installed: boolean;
    installed_path: string | null;
    external_engine_running: boolean;
    config_exists: boolean;
    service_conflict: boolean;
  } | null;
}
