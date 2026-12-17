// Export and import of the settings (phase 23): the types and calls.
import { call, type Job } from "../../lib/api";
import type { Hunk } from "../php/api";
import type { Item } from "../setup/api";

export type Part = "tools" | "php" | "sites" | "app" | "integration";
export const PARTS: Part[] = ["tools", "php", "sites", "app", "integration"];

export type LeftOut = { kind: string; count: number };

export type ExportView = {
  tools: Record<string, string[]>;
  sites: number;
  overrides: number;
  leftOut: LeftOut[];
};

export type ToolStep = {
  item: Item;
  asked: string;
  version: string | null;
  action: "install" | "keep" | "skip";
  activate: boolean;
};

export type Conflict = { id: string; here: string; there: string; replace: boolean };

export type Note = { code: string; subject: string };

export type ImportPlan = {
  /** Which planning this is: only the one shown is applied. */
  check: number;
  fresh: boolean;
  tools: ToolStep[];
  files: { name: string; hunks: Hunk[] }[];
  overrides: { build: string; hunks: Hunk[] }[];
  conflicts: Conflict[];
  notes: Note[];
  integration: { userPath: boolean; autostart: boolean; shellHook: string[] };
  /** MySQL and PostgreSQL without data: made with the password of the databases. */
  databases: Item[];
};

/** A refused file has a `code`; any other failure only the message. */
export type Refusal = { code: string | null; message: string };

export const getExport = () => call<ExportView>("get_export");
/** `null` when the picker was cancelled. */
export const saveExport = () => call<string | null>("save_export");
export const pickImportFile = () => call<string | null>("pick_import_file");
export const planImport = (file: string, parts: Part[], replace: string[]) =>
  call<ImportPlan>("plan_import", { file, choices: { parts, replace } });
export const startImport = (check: number, password: string | null) =>
  call<Job>("start_import", { check, password });
