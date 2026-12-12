/** One line of a transcript imported from another tool (Teams...). */
export interface ImportedLine {
  readonly startSec: number;
  readonly speaker: string | null;
  readonly text: string;
}

/** A transcript imported from another tool; `source` names its block in the exported file. */
export interface ImportedTranscript {
  readonly source: string;
  readonly lines: readonly ImportedLine[];
}
