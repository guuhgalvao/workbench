import { useT } from "../../lib/i18n";

/** The skeleton of a screen while its data comes: gray cards in place of
 * the real ones (instead of "Carregando…" in the subtitle). */
export function LoadingState({ cards = 3 }: { cards?: number }) {
  const t = useT();
  return (
    <div role="status" aria-busy="true" aria-label={t("common.states.loadingLabel")} className="flex flex-col gap-1 pt-5">
      <div className="skeleton mb-2 h-4 w-40 rounded-control" />
      {Array.from({ length: cards }, (_, i) => (
        <div
          key={i}
          className="flex min-h-[68px] items-center gap-4 rounded-control border border-card-stroke bg-card px-4 py-3"
        >
          <div className="skeleton size-5 rounded-control" />
          <div className="flex flex-1 flex-col gap-2">
            <div className="skeleton h-3 w-1/3 rounded-control" />
            <div className="skeleton h-3 w-2/3 rounded-control" />
          </div>
        </div>
      ))}
      <span className="sr-only">{t("common.states.loading")}</span>
    </div>
  );
}
