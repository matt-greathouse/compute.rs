import { invoke } from "@tauri-apps/api/core";
export type ServiceStatus =
  "checking" | "starting" | "running" | "stopping" | "stopped" | "failed";
export const act = (name: string) =>
  invoke<{
    path?: string;
    message?: string;
    running: boolean;
    status: ServiceStatus;
    accessibility: boolean;
    screen_capture: boolean | null;
    portal_required?: boolean;
  }>("action", { name });
