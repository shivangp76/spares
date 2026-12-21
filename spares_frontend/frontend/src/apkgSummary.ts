import type { ImportApkgResponse } from "./types/spares";
import { tagList } from "./utils";

/**
 * What importing an Anki package did, or would do (`dryRun`), in a sentence or a few: with the
 * first warnings after an import, as a preview lists them all.
 */
export function apkgSummary(imported: ImportApkgResponse, name: string, dryRun = false): string {
  const parts = [
    `${dryRun ? "Would import" : "Imported"} ${imported.note_count} note(s), ${imported.card_count} card(s), ${imported.review_count} review(s), and ${imported.media_count} media file(s) from ${name}.`,
  ];
  if (imported.parsers_added.length > 0)
    parts.push(
      `${dryRun ? "Would add" : "Added"} the parser(s) ${tagList(imported.parsers_added)}.`,
    );
  if (imported.duplicate_notes > 0)
    parts.push(
      `${dryRun ? "Would leave" : "Left"} out ${imported.duplicate_notes} note(s) imported from it before.`,
    );
  if (imported.skipped_notes > 0)
    parts.push(`${dryRun ? "Would skip" : "Skipped"} ${imported.skipped_notes} note(s).`);
  // A preview lists them
  if (!dryRun && imported.settings_set.length > 0)
    parts.push(`Set ${imported.settings_set.length} setting(s) from Anki's.`);
  if (!dryRun && imported.warnings.length > 0) parts.push(imported.warnings.slice(0, 3).join(" "));
  return parts.join(" ");
}
