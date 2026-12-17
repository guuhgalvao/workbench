// Settings > Root (phase 23): where the Workbench is, which root is the
// integrated one, and repairing a moved or copied root.
import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import { FluentIcon, G } from "../../components/FluentIcon";
import { SettingsCard, SettingsGroup } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { useT } from "../../lib/i18n";
import type { Fix } from "../doctor/api";
import { FixDialog } from "../doctor/FixDialog";
import { getRoot } from "./api";

export function RootGroup() {
  const t = useT();
  const qc = useQueryClient();
  const [fix, setFix] = useState<Fix | null>(null);
  const root = useQuery({ queryKey: ["root"], queryFn: getRoot }).data;
  if (!root) return null;

  const { state } = root.status;
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  const here = root.integrated !== null && same(root.integrated, root.root);
  const from = "from" in root.status ? root.status.from : null;
  const status =
    state === "moved"
      ? t("settings.root.moved", { dir: from ?? "" })
      : state === "copied"
        ? t("settings.root.copied", { dir: from ?? "" })
        : state === "other-pc"
          ? t("settings.root.otherPc")
          : here
            ? t("settings.root.integrated")
            : root.integrated
              ? t("settings.root.other", { dir: root.integrated })
              : t("settings.root.none");

  return (
    <>
      <SettingsGroup title={t("settings.root.group")}>
        <SettingsCard icon={<FluentIcon glyph={G.folder} />} title={root.root} description={status}>
          {(state === "moved" || state === "copied" || state === "other-pc") && (
            <Button onClick={() => setFix("repair-root")}>{t("settings.root.repair")}</Button>
          )}
          {!here && root.integrated !== null && (state === "same" || state === "unknown") && (
            <Button onClick={() => setFix("integrate-root-here")}>{t("settings.root.integrateHere")}</Button>
          )}
        </SettingsCard>
      </SettingsGroup>
      <FixDialog
        fix={fix}
        onClose={() => {
          setFix(null);
          qc.invalidateQueries({ queryKey: ["root"] });
        }}
      />
    </>
  );
}
