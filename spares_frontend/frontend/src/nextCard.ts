// Getting the card a review is likely to show next ready while the current one is shown, so that
// rating shows it at once.
import { fetchFile, getQueuePositions, getReviewCardById } from "./api/client";
import { isPendingRender } from "./local/copy";
import { convertAhead } from "./local/pandoc";
import type { GetReviewCardResponse, ReviewFilter } from "./types/spares";
import { lastReviewWidth, widthInputs } from "./typst/width";

/**
 * Asks for the card the review with `filter` would show next, other than `shownCardId` (the card
 * being reviewed, which stays first in the queue until it is rated), and prepares it: a Typst
 * card's sides are compiled at the width review cards were last shown at, and a Markdown card of a
 * note changed on this device is converted with pandoc, which also starts pandoc's worker. Another
 * Markdown card gets its front's HTML. Resolves to the card once it is ready to show, or to `null`
 * if there is none.
 *
 * On a device that keeps a copy of the collection, the copy answers. Otherwise the server does,
 * and nothing is prepared when it can't be reached.
 */
export async function prepareNextCard(
  filter: ReviewFilter | null,
  shownCardId?: number,
): Promise<GetReviewCardResponse | null> {
  const { positions } = await getQueuePositions({
    filter,
    match_query: null,
    limit: 2,
  });
  const next = positions.find((position) => position.card_id !== shownCardId);
  if (!next) return null;
  const card = await getReviewCardById(next.card_id, filter ?? undefined);
  if (!card) return null;
  if (card.device_sources && isPendingRender(card.note_id)) {
    convertAhead(card.device_sources.card_front);
    convertAhead(card.device_sources.card_back);
  }
  if (card.card_front_web_path !== undefined && card.front_html === undefined)
    card.front_html = await (await fetchFile(card.card_front_web_path)).text();
  const width = lastReviewWidth();
  if (!card.browser_sources || width === null) return card;
  const { precompileTypst } = await import("./typst/compiler");
  const inputs = widthInputs(width);
  // One that fails is compiled again when it is shown, which then shows the error
  await Promise.allSettled([
    precompileTypst(card.browser_sources.card_front, inputs),
    precompileTypst(card.browser_sources.card_back, inputs),
  ]);
  return card;
}
