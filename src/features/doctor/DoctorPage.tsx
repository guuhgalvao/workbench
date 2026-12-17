import { useState } from "react";
import { useQuery } from "@tanstack/react-query";

import { type AdminRequest, type CheckStatus, type Finding, type Fix, runDoctor } from "./api";
import { checkSummary, checkTitle, findingAction, findingCommand, findingText, fixLabel } from "./text";
import { copyText } from "../../lib/api";
import { cn } from "../../lib/utils";
import { Trans, useT } from "../../lib/i18n";
import { G } from "../../components/FluentIcon";
import { Expander, InfoBar, PageHeader } from "../../components/Settings";
import { StatusIcon } from "../../components/StatusIcon";
import { Button } from "../../components/ui/button";
import { CommandBar } from "../../components/settings/CommandBar";
import { FixDialog } from "./FixDialog";
import { AdminDialog } from "./AdminDialog";

type Handlers = { onFix: (fix: Fix) => void; onAdmin: (r: AdminRequest) => void };

function FindingRow({ f, onFix, onAdmin }: { f: Finding } & Handlers) {
  const t = useT();
  const text = findingText(f);
  const command = findingCommand(f);
  const admin = findingAction(f);
  return (
    <div className="flex items-start gap-3 border-t border-divider py-3 pr-4 pl-[52px] first:border-t-0">
      <StatusIcon status={f.severity} size={14} className="mt-[3px]" />
      <div className="min-w-0 flex-1">
        <div className="text-body">{text.title}</div>
        {text.subject && <div className="selectable text-mono break-all text-fg-2">{text.subject}</div>}
        {text.hint && <div className="selectable mt-0.5 text-caption text-fg-2">{text.hint}</div>}
      </div>
      {admin ? (
        <Button variant="standard" className="shrink-0" onClick={() => onAdmin(admin)}>
          {t("doctor.finding.resolve")}
        </Button>
      ) : (
        command && (
        <Button variant="standard" className="shrink-0" onClick={() => copyText(command)}>
          {t("doctor.finding.copyCommand")}
        </Button>
        )
      )}
      {f.fixes && f.fixes.length > 0 && (
        <div className="flex shrink-0 flex-wrap justify-end gap-2">
          {f.fixes.map((fix, i) => (
            <Button key={fix} variant={i === 0 ? "accent" : "standard"} onClick={() => onFix(fix)}>
              {fixLabel(fix)}
            </Button>
          ))}
        </div>
      )}
    </div>
  );
}

function CheckCard({ c, onFix, onAdmin }: { c: CheckStatus } & Handlers) {
  const t = useT();
  const real = c.findings.filter((f) => f.severity !== "info");
  const notes = c.findings.filter((f) => f.severity === "info");
  const [open, setOpen] = useState(c.state !== "ok");
  const body =
    c.findings.length === 0 ? (
      <div className="py-3 pr-4 pl-[52px] text-caption text-fg-2">{t("doctor.page.nothing")}</div>
    ) : (
      <>
        {real.map((f, i) => (
          <FindingRow key={i} f={f} onFix={onFix} onAdmin={onAdmin} />
        ))}
        {notes.length > 0 && (
          <div className={cn("py-3 pr-4 pl-[52px]", real.length > 0 && "border-t border-divider")}>
            <div className="text-caption text-fg-2">{t("doctor.page.notes")}</div>
            <ul className="mt-1 flex flex-col gap-1">
              {notes.map((f, i) => (
                <li key={i} className="flex items-center gap-2 text-caption text-fg-2">
                  <StatusIcon status="info" size={12} />
                  {findingText(f).title}
                  {findingAction(f) && (
                    <Button variant="standard" className="ml-auto shrink-0" onClick={() => onAdmin(findingAction(f)!)}>
                      {t("doctor.finding.resolve")}
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          </div>
        )}
      </>
    );
  return (
    <Expander
      open={open}
      onOpenChange={setOpen}
      icon={<StatusIcon status={c.state} size={20} />}
      title={checkTitle(c.check)}
      description={checkSummary(c)}
    >
      {body}
    </Expander>
  );
}

export function DoctorPage() {
  const t = useT();
  const doctor = useQuery({ queryKey: ["doctor"], queryFn: runDoctor });
  const [fix, setFix] = useState<Fix | null>(null);
  const [admin, setAdmin] = useState<AdminRequest | null>(null);
  const checks = doctor.data ?? [];
  const errors = checks.filter((c) => c.state === "error").length;
  const warnings = checks.filter((c) => c.state === "warning").length;
  const summary = doctor.isPending
    ? t("doctor.page.checking")
    : errors + warnings === 0
      ? t("doctor.page.allGood")
      : [
          errors ? t("doctor.page.errors", { count: errors }) : null,
          warnings ? t("doctor.page.warnings", { count: warnings }) : null,
        ]
          .filter(Boolean)
          .join(" · ");

  return (
    <>
      <PageHeader
        subtitle={summary}
        commands={
          <CommandBar
            primary={[
              {
                label: t("doctor.page.again"),
                glyph: G.refresh,
                accent: true,
                disabled: doctor.isFetching,
                onClick: () => doctor.refetch(),
              },
            ]}
          />
        }
      />
      <div className="flex flex-col gap-1 pt-4 pb-10">
        {doctor.isError && (
          <InfoBar status="error" title={t("doctor.page.failed")} detail={String(doctor.error)} />
        )}
        {/* Key by state so a check that changes state re-opens or closes itself. */}
        {checks.map((c) => (
          <CheckCard key={`${c.check}-${c.state}`} c={c} onFix={setFix} onAdmin={setAdmin} />
        ))}
        <p className="mt-3 text-caption text-fg-3">
          <Trans text={t("doctor.page.cli")} components={{ code: <span className="text-mono" /> }} />
        </p>
      </div>
      <FixDialog fix={fix} onClose={() => setFix(null)} />
      <AdminDialog request={admin} onClose={() => setAdmin(null)} />
    </>
  );
}
