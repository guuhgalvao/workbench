// "Personalizar" the Painel (revision 0.17.x): a dialog with a toggle per
// card, to show or hide it. The order of the columns is fixed.
import { useT } from "../../lib/i18n";
import { AppIcon, type IconName } from "../../components/icons/AppIcon";
import { Button } from "../../components/ui/button";
import {
  Dialog,
  DialogBody,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from "../../components/ui/dialog";
import { Switch } from "../../components/ui/switch";
import { CUSTOMIZABLE, type CardId } from "./layout";

export const CARD_ICON: Record<CardId, IconName> = {
  services: "services-group",
  versions: "languages",
  sites: "sites",
  projects: "projects",
  downloads: "downloads",
  doctor: "doctor",
  space: "cleanup",
  dns: "web",
  conflicts: "doctor",
  windows: "settings",
};

export function CustomizeDialog({
  open,
  onOpenChange,
  hidden,
  busy,
  onToggle,
  onReset,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  hidden: Set<string>;
  busy: boolean;
  onToggle: (id: CardId) => void;
  onReset: () => void;
}) {
  const t = useT();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogBody>
          <DialogTitle>{t("dashboard.edit.title")}</DialogTitle>
          <DialogDescription className="text-fg-2">{t("dashboard.edit.description")}</DialogDescription>
          <ul className="flex flex-col">
            {CUSTOMIZABLE.map((id) => (
              <li key={id} className="flex min-h-11 items-center gap-3 border-b border-divider last:border-b-0">
                <AppIcon name={CARD_ICON[id]} size={20} />
                <span className="flex-1 truncate text-body">{t(`dashboard.cards.${id}`)}</span>
                <Switch
                  aria-label={t("dashboard.edit.toggle", { card: t(`dashboard.cards.${id}`) })}
                  checked={!hidden.has(id)}
                  disabled={busy}
                  onCheckedChange={() => onToggle(id)}
                />
              </li>
            ))}
          </ul>
        </DialogBody>
        <DialogFooter>
          <Button disabled={busy || hidden.size === 0} onClick={onReset}>
            {t("dashboard.edit.reset")}
          </Button>
          <DialogClose asChild>
            <Button variant="accent">{t("dashboard.edit.done")}</Button>
          </DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
