// Sample data for `npm run dev`: the project detection of the Node screen
// (phase 7). Loaded by lib/mock.ts, only in a plain browser.
import { project, UNHANDLED, wait } from "../../lib/mock";

export async function nodeMock(cmd: string, _args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "pick_project":
    case "detect_project":
      await wait(150);
      return project();
    default:
      return UNHANDLED;
  }
}
