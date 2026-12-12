/** Template that compares the transcript sources of a meeting (P8). */
export const DIVERGENCES_TEMPLATE = 'divergences';

/** Transcript sources of a meeting: the audio transcript (when it has one) plus the imported ones. */
export function countSources(hasAudioTranscript: boolean, importedCount: number): number {
  return (hasAudioTranscript ? 1 : 0) + importedCount;
}

/** The tabs a report may fill: `divergences` only with at least two sources. */
export function offerableTemplates<T extends { readonly name: string }>(
  options: readonly T[],
  sourceCount: number,
): readonly T[] {
  return sourceCount >= 2 ? options : options.filter((option) => option.name !== DIVERGENCES_TEMPLATE);
}
