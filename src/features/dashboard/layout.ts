// The cards of the dashboard: the ids that `data\settings.json` (`dashboard`)
// can name and the two columns (revision 0.17.x). A card is only shown or
// hidden now: the columns have a fixed order, and the saved `order` is kept
// and written back as it is, so nothing a newer or older Workbench saved is
// lost.

/** The cards the settings can name, in the order of the app. `doctor` no
 * longer is a card (the status card on top says it), but its id stays so a
 * saved `hidden` list is not changed. */
export const CARDS = [
  "services",
  "versions",
  "sites",
  "projects",
  "downloads",
  "doctor",
  "space",
  "dns",
  "conflicts",
  "windows",
] as const;

export type CardId = (typeof CARDS)[number];

/** The cards of each column, in the order they are shown: the left one is
 * what is being worked on (services, projects, sites), the right one the
 * state of the machine (versions, queue, space, DNS, conflicts, Windows). */
export const LEFT: CardId[] = ["services", "projects", "sites"];
export const RIGHT: CardId[] = ["versions", "downloads", "space", "dns", "conflicts", "windows"];

/** What "Personalizar" lists: the cards that are on the page. */
export const CUSTOMIZABLE: CardId[] = [...LEFT, ...RIGHT];
