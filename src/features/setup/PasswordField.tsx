// "Senha dos bancos": root of MySQL and postgres of PostgreSQL. Suggested by
// the generator of Windows, required, with another one on request. Used by
// the assistant and by an import that makes the databases.
import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";

import { SettingsGroup } from "../../components/Settings";
import { Button } from "../../components/ui/button";
import { useT } from "../../lib/i18n";
import { newSetupPassword } from "./api";

/** Printable ASCII, 8 to 128: what `scram::check_password` takes. */
const RULE = /^[!-~]{8,128}$/;

export type DatabasePassword = {
  value: string;
  set: (value: string) => void;
  draw: () => void;
  drawing: boolean;
  ok: boolean;
};

/** The password, generated once while `enabled`. */
export function useDatabasePassword(enabled: boolean): DatabasePassword {
  const [typed, setTyped] = useState<string | null>(null);
  const generated = useQuery({
    queryKey: ["setup-password"],
    queryFn: newSetupPassword,
    enabled,
    staleTime: Infinity,
    gcTime: 0,
  });
  const draw = useMutation({ mutationFn: newSetupPassword, onSuccess: setTyped });
  const value = typed ?? generated.data ?? "";
  return {
    value,
    set: setTyped,
    draw: () => draw.mutate(),
    drawing: draw.isPending,
    ok: !enabled || RULE.test(value),
  };
}

export function PasswordField({ p }: { p: DatabasePassword }) {
  const t = useT();
  const [reveal, setReveal] = useState(false);
  return (
    <SettingsGroup title={t("setup.summary.password")}>
      <div className="flex flex-wrap items-center gap-2">
        <input
          type={reveal ? "text" : "password"}
          className="textbox w-72 font-mono"
          aria-label={t("setup.summary.password")}
          autoComplete="new-password"
          spellCheck={false}
          value={p.value}
          onChange={(e) => p.set(e.target.value)}
        />
        <Button onClick={() => setReveal(!reveal)}>
          {t(reveal ? "setup.summary.passwordHide" : "setup.summary.passwordShow")}
        </Button>
        <Button disabled={p.drawing} onClick={p.draw}>
          {t("setup.summary.passwordNew")}
        </Button>
      </div>
      <p className="text-caption text-fg-2">{t("setup.summary.passwordNote")}</p>
      {!p.ok && p.value !== "" && <p className="text-caption text-fg-2">{t("setup.summary.passwordRule")}</p>}
    </SettingsGroup>
  );
}
