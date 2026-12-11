/**
 * Mirrors the Rust `FolderDto` (`#[serde(rename_all = "camelCase")]`).
 */
export interface FolderDto {
  readonly id: string;
  readonly name: string;
  readonly createdAt: string;
  readonly position: number;
  /** Id of the category this folder is a series of; `null` for a category. */
  readonly parentId?: string | null;
}
