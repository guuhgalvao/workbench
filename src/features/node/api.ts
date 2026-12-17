// Node (phase 7): the version a project asks for.
import { call, type ToolEntry } from "../../lib/api";

/** `node_project::Resolution`. */
export type ProjectResolution = {
  spec: { file: string; source: "nvmrc" | "node-version" | "engines"; raw: string };
  understood: boolean;
  installed: { name: string; version: string; dir: string } | null;
  suggestion: Omit<ToolEntry, "state" | "active"> | null;
};

export type ProjectView = { dir: string; resolution: ProjectResolution | null };

export const pickProject = () => call<ProjectView | null>("pick_project");
export const detectProject = (dir: string) => call<ProjectView>("detect_project", { dir });
