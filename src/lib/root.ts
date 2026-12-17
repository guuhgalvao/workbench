// The root of the Workbench (phase 23): the folder of the Workbench.exe, not a
// fixed path. It comes from `get_app_info` and never changes while the app runs.
import { useQuery } from "@tanstack/react-query";

import { getAppInfo } from "../features/settings/api";

/** The root folder, empty until the app answers. */
export function useRoot(): string {
  const info = useQuery({ queryKey: ["app-info"], queryFn: getAppInfo, staleTime: Infinity });
  return info.data?.root ?? "";
}
