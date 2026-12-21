import { describe, expect, test } from "bun:test";

import { apkgSummary } from "./apkgSummary";
import type { ImportApkgResponse } from "./types/spares";

const response = (fields: Partial<ImportApkgResponse>): ImportApkgResponse => ({
  note_count: 11,
  card_count: 20,
  review_count: 6,
  media_count: 4,
  skipped_notes: 0,
  duplicate_notes: 0,
  note_ids: [],
  parsers_added: [],
  event_ids: [],
  warnings: [],
  settings_set: [],
  settings_kept: [],
  settings_notes: [],
  ...fields,
});

describe("apkgSummary", () => {
  test("says what an import did", () => {
    expect(apkgSummary(response({}), "deck.apkg")).toBe(
      "Imported 11 note(s), 20 card(s), 6 review(s), and 4 media file(s) from deck.apkg.",
    );
  });

  test("says what a dry run would do, leaving the warnings to its list", () => {
    expect(
      apkgSummary(
        response({
          duplicate_notes: 3,
          skipped_notes: 1,
          parsers_added: ["markdown"],
          warnings: ["Skipped Anki note 1: its fields are empty"],
        }),
        "deck.apkg",
        true,
      ),
    ).toBe(
      "Would import 11 note(s), 20 card(s), 6 review(s), and 4 media file(s) from deck.apkg. Would add the parser(s) `markdown`. Would leave out 3 note(s) imported from it before. Would skip 1 note(s).",
    );
  });

  test("counts the settings an import set, which a preview lists", () => {
    const fields = { settings_set: ["day_starts_at = 5", "load_balance = false"] };
    expect(apkgSummary(response(fields), "a.colpkg")).toEndWith("Set 2 setting(s) from Anki's.");
    expect(apkgSummary(response(fields), "a.colpkg", true)).not.toContain("setting(s)");
  });

  test("names the first warnings after an import", () => {
    const warnings = ["a", "b", "c", "d"];
    expect(apkgSummary(response({ warnings }), "x.apkg")).toEndWith(" a b c");
  });
});
