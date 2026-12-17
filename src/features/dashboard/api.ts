// The services of the tray (phase 8), shown on the Painel and on the screen of
// each service.
import { call, on } from "../../lib/api";

/** `service::PortOwner`. */
export type PortOwner = { port: number; addr: string; pid: number; name: string; exe: string | null };

/** `service::ServiceStatus` (with the flattened `service::State`). */
export type ServiceStatus = {
  key: string;
  label: string;
  pid: number | null;
  ports: number[];
  since: string | null;
  uptimeSecs: number | null;
  restarts: number;
  conflicts: PortOwner[];
  log: string;
  /** What the service printed that matters (the public URL of a tunnel). */
  found?: string;
} & (
  | { state: "stopped" }
  | { state: "starting" }
  | { state: "running" }
  | { state: "stopping" }
  | { state: "restarting"; attempt: number; of: number }
  | { state: "failed"; message: string }
);

/** `services::ExternalService` (PostgreSQL). */
export type ExternalService = {
  name: string;
  display: string;
  running: boolean;
  automatic: boolean;
  pid: number | null;
  listens: string[];
};

export type ServicesView = {
  services: ServiceStatus[];
  autostart: Record<string, boolean>;
  installed: Record<string, boolean>;
  windows: ExternalService[];
  pipeError: string | null;
};

export type StopOutcome = { wasRunning: boolean; forced: boolean };

export const getServices = () => call<ServicesView>("get_services");
export const startService = (key: string) => call<ServiceStatus>("start_service", { key });
export const stopService = (key: string) => call<StopOutcome>("stop_service", { key });
export const restartService = (key: string) => call<ServiceStatus>("restart_service", { key });
export const startAllServices = () => call<string[]>("start_all_services");
export const stopAllServices = () => call<void>("stop_all_services");
export const getServiceLog = (key: string, lines: number) =>
  call<string[]>("get_service_log", { key, lines });
export const openServiceLog = (key: string) => call<void>("open_service_log", { key });
export const setServiceAutostart = (key: string, on: boolean) =>
  call<void>("set_service_autostart", { key, on });
/** A service changed state (started, stopped, failed, restarted). */
export const onServicesChanged = (cb: () => void) => on<null>("services-changed", () => cb());
