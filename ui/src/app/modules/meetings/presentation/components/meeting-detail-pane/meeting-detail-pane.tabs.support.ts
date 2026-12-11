/** Pure rules of the detail pane tab strip (P6): extra tabs, default tab, edited-in-file marks. */

export const TRANSCRIPT_TAB = 'transcript';
export const NOTES_TAB = 'notes';
export const PASTED_TAB = 'pasted';

/** Tabs whose content is projected by the shell instead of rendered from a summary template. */
export const isProjectedTab = (tab: string): boolean => tab === NOTES_TAB || tab === PASTED_TAB;

/**
 * Tab opened when a meeting is shown: "Mes notes" for a live or blank (no audio, no transcript)
 * meeting, otherwise the first template ("Résumé"); the transcript when no template is loaded yet.
 */
export const defaultTabFor = (live: boolean, blank: boolean, firstTemplate: string | undefined): string => {
  if (live || blank) {
    return NOTES_TAB;
  }
  return firstTemplate ?? TRANSCRIPT_TAB;
};

/** Tab that shows a given file zone (`block:summary:<tpl>`, `block:notes`, ...), if any. */
export const tabOfZone = (zone: string): string | undefined => {
  if (zone === 'block:notes') {
    return NOTES_TAB;
  }
  if (zone.startsWith('block:pasted:')) {
    return PASTED_TAB;
  }
  if (zone.startsWith('block:transcript:')) {
    return TRANSCRIPT_TAB;
  }
  if (zone.startsWith('block:summary:')) {
    return zone.slice('block:summary:'.length);
  }
  return undefined;
};

/** Tabs whose zone was modified in the exported file. */
export const editedTabs = (fileEdited: readonly string[] | undefined): ReadonlySet<string> => {
  const tabs = new Set<string>();
  for (const zone of fileEdited ?? []) {
    const tab = tabOfZone(zone);
    if (tab !== undefined) {
      tabs.add(tab);
    }
  }
  return tabs;
};
