/** Language of the fixed labels of the summary prompts (`Acté`, `Qui :`...). */
export type LabelLanguageCode = 'fr' | 'en';

export const DEFAULT_LABEL_LANGUAGE: LabelLanguageCode = 'fr';

/**
 * Maps onto the Rust commands `get_label_language` and `set_label_language`.
 * Independent of the summary output language.
 */
export abstract class SummaryLabelsPort {
  abstract get(): Promise<LabelLanguageCode>;
  abstract save(code: LabelLanguageCode): Promise<void>;
}
