// Types and calls of the Java screen (phase 20): `integration::java_env`,
// read only.
import { call } from "../../lib/api";

export type JdkHome = { path: string; version: string | null; ours: boolean; exists: boolean };

export type AndroidEnv = {
  homeUser: string | null;
  homeSystem: string | null;
  sdkRoot: string | null;
  valid: boolean;
  platformTools: boolean;
  adbInPath: boolean;
  cmdlineTools: boolean;
  platforms: string[];
  buildTools: string[];
  ndk: string[];
};

export type GradleEnv = { userHome: string; set: boolean; dists: string[] };

export type JavaView = {
  env: {
    user: JdkHome | null;
    system: JdkHome | null;
    effective: JdkHome | null;
    systemPath: string[];
    android: AndroidEnv;
    gradle: GradleEnv;
  };
  processes: { pid: number; home: string }[];
  /** Bytes of `caches`, `wrapper\dists` and `jdks`, only when asked. */
  gradleSizes: [number, number, number] | null;
};

export const getJavaEnv = (sizes: boolean) => call<JavaView>("get_java_env", { sizes });
