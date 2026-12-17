// Sample data for `npm run dev`: the Painel: the services, their logs and the
// Windows services (phase 8). Loaded by lib/mock.ts, only in a plain browser.
import { postgres, service, services, svcState, UNHANDLED, wait, emptyRoot } from "../../lib/mock";

const svcAutostart: Record<string, boolean> = { mysql: true, postgresql: false, mailpit: false, nginx: true };
const logLines = [
  "2026-11-24T09:12:40 == starting MySQL 8.4.13.1: C:\\workbench\\bin\\mysql\\mysql-8.4.13.1-winx64\\bin\\mysqld.exe --defaults-file=C:\\workbench\\etc\\mysql\\my.ini --console",
  "2026-11-24T09:12:40 2026-11-24T12:12:40.512031Z 0 [System] [MY-015015] [Server] MySQL Server - start.",
  "2026-11-24T09:12:41 2026-11-24T12:12:41.002113Z 1 [System] [MY-013576] [InnoDB] InnoDB initialization has started.",
  "2026-11-24T09:12:42 2026-11-24T12:12:42.418770Z 0 [System] [MY-010931] [Server] mysqld: ready for connections. Version: '8.4.13'  port: 3306  MySQL Community Server - GPL.",
  "2026-11-24T09:12:42 == running",
];

export async function dashboardMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_services":
      await wait(120);
      return {
        services: emptyRoot ? services().map((s) => ({ ...s, state: "stopped" as const, pid: null })) : services(),
        autostart: svcAutostart,
        installed: emptyRoot ? {} : { mysql: true, postgresql: true, mailpit: true, nginx: true, "php-8.4": true, "php-8.5": true },
        windows: postgres,
        pipeError: null,
      };
    case "start_service":
    case "restart_service":
      await wait(900);
      svcState[String(args?.key)] = "running";
      if (args?.key === "nginx") {
        svcState["php-8.4"] = "running";
        svcState["php-8.5"] = "running";
      }
      return service(String(args?.key));
    case "stop_service":
      await wait(600);
      svcState[String(args?.key)] = "stopped";
      if (args?.key === "nginx") {
        svcState["php-8.4"] = "stopped";
        svcState["php-8.5"] = "stopped";
      }
      return { wasRunning: true, forced: false };
    case "start_all_services":
      await wait(900);
      svcState.mysql = "running";
      svcState.mailpit = "running";
      return [];
    case "stop_all_services":
      await wait(600);
      svcState.mysql = "stopped";
      svcState.mailpit = "stopped";
      return null;
    case "get_service_log":
      return args?.key === "mysql" ? logLines : ["2026-11-24T09:20:01 == starting Mailpit 1.34.0"];
    case "set_service_autostart":
      svcAutostart[String(args?.key)] = Boolean(args?.on);
      return null;
    case "open_service_log":
      return null;
    default:
      return UNHANDLED;
  }
}
