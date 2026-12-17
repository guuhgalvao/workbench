// Java screen (phase 20): the Temurin versions in bin\java, the download
// queue, `JAVA_HOME` and, read only, the Android SDK and the Gradle folder of
// this PC.
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { getState } from "../../lib/api";
import { FluentIcon, G } from "../../components/FluentIcon";
import { useT } from "../../lib/i18n";
import { formatSize } from "../../lib/format";
import { Expander, ExpanderRow, InfoBar, SettingsCard, SettingsGroup } from "../../components/Settings";
import { JobsGroup, useJobs } from "../../components/Downloads";
import { Button } from "../../components/ui/button";
import {
  AvailableTool,
  ToolHeader,
  ToolIntegration,
  ToolPending,
  ToolVersions,
  useCatalog,
  versionsTitle,
} from "../../components/ToolParts";
import { getJavaEnv, type JavaView, type JdkHome } from "./api";

const Mono = ({ children }: { children: string }) => <span className="selectable text-mono break-all">{children}</span>;

function useJdkText() {
  const t = useT();
  return (j: JdkHome) =>
    [
      j.ours ? t("java.home.ours") : t("java.home.other"),
      !j.exists ? t("java.home.noJava") : j.version ? `JDK ${j.version}` : t("java.home.unknownVersion"),
    ].join(" · ");
}

function JavaHome({ view, onShowDoctor }: { view: JavaView; onShowDoctor: () => void }) {
  const t = useT();
  const jdk = useJdkText();
  const { user, system, effective, systemPath } = view.env;
  return (
    <SettingsGroup title={t("java.home.title")}>
      {systemPath.length > 0 && (
        <InfoBar
          status="warning"
          title={t("java.home.systemPath")}
          detail={systemPath.join("; ")}
          action={<Button onClick={onShowDoctor}>{t("java.home.openDoctor")}</Button>}
        />
      )}
      <SettingsCard
        icon={<FluentIcon glyph={G.devTools} size={20} />}
        title={t("java.home.used")}
        description={
          effective ? (
            <>
              <Mono>{effective.path}</Mono>
              <div>{jdk(effective)}</div>
            </>
          ) : (
            t("java.home.notSet")
          )
        }
      />
      {system && user && (
        <SettingsCard
          icon={<FluentIcon glyph={G.info} size={20} />}
          title={t("java.home.system")}
          description={
            <>
              <Mono>{system.path}</Mono>
              <div>{jdk(system)}</div>
              <div>{t("java.home.userWins")}</div>
            </>
          }
        />
      )}
    </SettingsGroup>
  );
}

function Android({ view }: { view: JavaView }) {
  const t = useT();
  const a = view.env.android;
  const yes = (b: boolean) => (b ? t("java.yes") : t("java.no"));
  const list = (v: string[]) => (v.length ? <Mono>{v.join(", ")}</Mono> : t("java.none"));
  const home = a.homeUser ?? a.homeSystem ?? a.sdkRoot;
  return (
    <Expander
      icon={<FluentIcon glyph={G.plug} size={20} />}
      title={t("java.android.title")}
      description={
        !home ? t("java.android.notSet") : !a.valid ? t("java.android.invalid") : t("java.android.readOnly")
      }
    >
      {a.homeUser && <ExpanderRow title={t("java.android.homeUser")} description={<Mono>{a.homeUser}</Mono>} />}
      {a.homeSystem && <ExpanderRow title={t("java.android.homeSystem")} description={<Mono>{a.homeSystem}</Mono>} />}
      {a.sdkRoot && <ExpanderRow title="ANDROID_SDK_ROOT" description={<Mono>{a.sdkRoot}</Mono>} />}
      {!home && <ExpanderRow description={t("java.android.notSetText")} />}
      {a.valid && (
        <>
          <ExpanderRow title="platform-tools" description={t("java.android.adb", { present: yes(a.platformTools), path: yes(a.adbInPath) })} />
          <ExpanderRow title="cmdline-tools" description={yes(a.cmdlineTools)} />
          <ExpanderRow title="platforms" description={list(a.platforms)} />
          <ExpanderRow title="build-tools" description={list(a.buildTools)} />
          <ExpanderRow title="NDK" description={list(a.ndk)} />
        </>
      )}
    </Expander>
  );
}

function Gradle({ view, measuring, onMeasure }: { view: JavaView; measuring: boolean; onMeasure: () => void }) {
  const t = useT();
  const g = view.env.gradle;
  const sizes = view.gradleSizes;
  return (
    <Expander
      icon={<FluentIcon glyph={G.package} size={20} />}
      title={t("java.gradle.title")}
      description={t("java.gradle.readOnly")}
    >
      <ExpanderRow
        title={g.set ? "GRADLE_USER_HOME" : t("java.gradle.default")}
        description={<Mono>{g.userHome}</Mono>}
      />
      <ExpanderRow
        title={t("java.gradle.dists")}
        description={g.dists.length ? <Mono>{g.dists.join(", ")}</Mono> : t("java.none")}
      />
      <ExpanderRow
        title={t("java.gradle.sizes")}
        description={
          sizes
            ? ["caches", "wrapper\\dists", "jdks"].map((n, i) => `${n} ${formatSize(sizes[i])}`).join(" · ")
            : t("java.gradle.sizesText")
        }
      >
        <Button disabled={measuring} onClick={onMeasure}>
          {measuring ? t("java.gradle.measuring") : t("java.gradle.measure")}
        </Button>
      </ExpanderRow>
      <ExpanderRow
        title={t("java.gradle.running")}
        description={
          view.processes.length ? (
            <span className="selectable text-mono break-all whitespace-pre-line">
              {view.processes.map((p) => `PID ${p.pid} · ${p.home}`).join("\n")}
            </span>
          ) : (
            t("java.none")
          )
        }
      />
    </Expander>
  );
}

export function JavaPage({ onShowDoctor }: { onShowDoctor: () => void }) {
  const t = useT();
  const state = useQuery({ queryKey: ["state"], queryFn: getState });
  const [sizes, setSizes] = useState(false);
  const view = useQuery({
    queryKey: ["java-env", sizes],
    queryFn: () => getJavaEnv(sizes),
    placeholderData: (previous) => previous,
  });
  const catalog = useCatalog("java");
  const jobs = useJobs().filter((j) => j.tool === "java");

  if (state.isPending) return <ToolPending />;
  if (state.isError) return <ToolPending error={state.error} />;

  const s = state.data;
  const releases = (catalog.catalog.data)?.entries ?? [];
  /** The line of an LTS version (`21`), for its badge. */
  const ltsOf = (version: string) => {
    const major = version.split(".")[0];
    return releases.some((e) => e.lts && e.version.split(".")[0] === major) ? major : undefined;
  };
  return (
    <>
      <ToolHeader tool="java" snap={s.java} />
      <div className="flex flex-col gap-1 pb-10">
        <ToolVersions
          tool="java"
          title={versionsTitle("java")}
          snap={s.java}
          catalog={catalog.catalog.data}
          ltsOf={ltsOf}
        />

        <JobsGroup jobs={jobs} />

        <SettingsGroup title={t("versions.available.title")}>
          <AvailableTool
            tool="java"
            catalog={catalog.catalog.data}
            loading={catalog.catalog.isPending}
            refreshing={catalog.refresh.isPending}
            onRefresh={() => catalog.refresh.mutate()}
            jobs={jobs}
          />
        </SettingsGroup>

        {view.isError && <InfoBar status="error" title={t("common.states.readFailed")} detail={String(view.error)} />}
        {view.data && (
          <>
            <JavaHome view={view.data} onShowDoctor={onShowDoctor} />
            <SettingsGroup title={t("java.builds")}>
              <Android view={view.data} />
              <Gradle view={view.data} measuring={sizes && view.isFetching} onMeasure={() => setSizes(true)} />
            </SettingsGroup>
          </>
        )}

        <ToolIntegration
          items={s.integration.items.filter((i) => /java/i.test(i.name))}
          ok={t("java.integrated")}
          onShowDoctor={onShowDoctor}
        />
      </div>
    </>
  );
}
