// Sample data for `npm run dev`: the Java screen (phase 20). Loaded by
// lib/mock.ts, only in a plain browser.
import { root, UNHANDLED, wait } from "../../lib/mock";
import type { JavaView } from "./api";

export async function javaMock(cmd: string, args?: Record<string, unknown>): Promise<unknown> {
  switch (cmd) {
    case "get_java_env": {
      await wait(150);
      const ours = { path: `${root}\\bin\\java\\current`, version: "21.0.13.1", ours: true, exists: true };
      const view: JavaView = {
        env: {
          user: ours,
          system: {
            path: "C:\\Program Files\\Eclipse Adoptium\\jdk-17.0.20.101-hotspot\\",
            version: "17.0.20.1",
            ours: false,
            exists: true,
          },
          effective: ours,
          systemPath: ["C:\\Program Files\\Eclipse Adoptium\\jdk-17.0.20.101-hotspot\\bin"],
          android: {
            homeUser: null,
            homeSystem: "C:\\Android\\Sdk",
            sdkRoot: null,
            valid: true,
            platformTools: true,
            adbInPath: true,
            cmdlineTools: true,
            platforms: ["android-34", "android-36"],
            buildTools: ["35.0.0", "36.0.0"],
            ndk: ["27.1.12297006"],
          },
          gradle: { userHome: "C:\\Android\\.gradle", set: true, dists: ["gradle-9.4.1-bin"] },
        },
        processes: [{ pid: 18244, home: `${root}\\bin\\java\\jdk-17.0.21.1-win-x64` }],
        gradleSizes: args?.sizes ? [4_610_000_000, 214_000_000, 0] : null,
      };
      return view;
    }
    default:
      return UNHANDLED;
  }
}
