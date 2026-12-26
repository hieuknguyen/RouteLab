import { invoke } from "@tauri-apps/api/core";
import type { Config, Proxy, Rule, Snapshot, Check, UpdateStatus, ApplicationList, ProcessIdentity, ApplicationProxyResult, EngineSetupStatus } from "./types";
export const api = {
  engineSetupStatus: () => invoke<EngineSetupStatus>("engine_setup_status"),
  installEngine: () => invoke<EngineSetupStatus>("install_engine"),
  runningApplications: () => invoke<ApplicationList>("running_applications"),
  removeApplicationProxy: (rule: Rule) => invoke<Snapshot>("remove_application_proxy", { rule }),
  deleteProxy: (id: string) => invoke<Snapshot>("delete_proxy", { id }),
  editProxy: (proxy: Proxy) => invoke<Snapshot>("edit_proxy", { proxy }),
  applyApplicationProxy: (application: ProcessIdentity, proxyId: string, allowRestart: boolean) =>
    invoke<ApplicationProxyResult>("apply_application_proxy", { application, proxyId, allowRestart }),
  runInBackground: () => invoke<void>("run_in_background"),
  updateStatus: () => invoke<UpdateStatus>("update_status"),
  checkUpdates: () => invoke<UpdateStatus>("check_updates"),
  installUpdate: () => invoke<void>("install_update"),
  snapshot: () => invoke<Snapshot>("snapshot"),
  save: (config: Config) => invoke<Snapshot>("save_config", { config }),
  check: (id: string) => invoke<Check>("check_proxy", { id }),
  startLocalProxy: (id: string) => invoke<Snapshot>("start_local_proxy", { id }),
  stopLocalProxy: (id: string) => invoke<Snapshot>("stop_local_proxy", { id }),
  startProfile: (id: string) => invoke<Snapshot>("start_profile", { id }),
  stopProfile: (id: string) => invoke<Snapshot>("stop_profile", { id }),
  startEngine: () => invoke<Snapshot>("start_engine"),
  stopEngine: () => invoke<Snapshot>("stop_engine"),
};
