# Main Concepts

This application provides tools for a local spaced repetition system. It aims to improve upon the feature set provided by [Anki](https://apps.ankiweb.net/), while also providing a convenient CLI.

## Note vs Card

A note contains information about one topic. A card is a note with some information removed. Clozes are used to create a card from a note. Multiple clozes can be used in one card.

See `spares_core::parsers::NoteSettings` for a full list of note settings.

### Note ids

Notes are named by short lowercase letter ids, such as `gir`, which also name their files (`typst/gir.typ`). Ids sort in creation order, and notes created together get ids next to each other. Ids are accepted in any case. How ids are chosen is documented on `spares_core::ids`.

## Clozes

Clozes are added to parts of a note to create a card. They are used to omit certain parts of a note and the remaining parts will be used as a prompt for recall. Note that multiple clozes can be used in a single card if the information is spread out.

Clozes can also be nested, but only across different cards.

Cloze settings can also reference other cards. For example, the `inh:` setting copies a source card's scheduling and review history onto a newly created card. See the [Inheriting SRS data from another card](workflows.md#inheriting-srs-data-from-another-card) workflow for details.

See `spares_core::parsers::ClozeSettings` for a full list of cloze settings.

See `spares_core::parsers::ClozeGroupingSettings` for a full list of cloze grouping settings.

## Tags

Tags are ways to connect notes together. They are generally used on a large scale, like grouping notes for a certain topic or class.

A card can also have tags of its own, which its note's other cards don't have, such as `hard` on the one card of a note you keep failing. Searching `tag=hard` finds a card when it or its note has the tag. A note's file shows its cards' tags on their clozes, right after the card's order, and pushing the file from the notes repository changes them:

```md
{{[o:1;tag:hard] Paris }} is the capital of {{[o:2,3;r:;tag:geography;rtag:hard] France }}.
```

`rtag:` is the reverse card's, for a cloze with `r:`. Writing `tag:` on a new cloze tags the card it creates. The tags of image occlusion and CLI cards are not written in the file, only kept by spares. Tag cards with `spares card edit --tags-to-add hard --ids 12` (or `--query`), with **Add tags to cards** on the web app's Cards page, or in the file, and take them away with `--tags-to-remove` or by deleting the key. A card's tags are listed beside its note's while reviewing, and in the Cards page's Card tags column.

A card you bury on two days without rating it in between gets the tag `buried` (see `TagBuriedConfig` on `spares_core::config`, the `[queue.tag_buried]` table of the [settings](getting_started.md#settings)), so `tag=buried` lists the cards you keep putting off, which are usually ones to rewrite, split or drop. The days need not follow each other, burying it again on the same day doesn't count, and only burying it yourself counts, not sibling burying. Rating the card starts its count again but leaves the tag; undoing the bury takes the tag too. Set `days = 0` to turn it off.

## Keywords

Keywords are used specifically for searching. For example, you may have multiple notes on Spanish irregular verbs. You may want to add "Irregular verbs" as a keyword to make it easy to find related notes. Keywords can be thought of as tags on a smaller scale. However, they are more flexible since they can contain longer phrases. It also removes the hassle of assigning these keywords to a hierarchy when the concept is too local. For example, it would be annoying to assign every little keyword like "Irregular verbs" and "Subjunctive" to the "spanish:grammar" tag since that relation would rarely be used. Keywords can contain more variation within their name (like case insensitivity) which can be taken care of when searching. Hence, they are less rigid than tags. Keywords can also be used to store the source of the data. For example, you might want to add the author, book title, and chapter number as keywords. Keywords are separated by commas for searching convenience.

## Linked Notes

Each note can contain multiple linked notes, which are searched for using the parser specification. Notes are referenced based on their keywords. This is useful for connecting ideas together. Linked notes also support fuzzy finding, so notes can be referenced even if there are minor differences in phrasing of the keywords. A note's pane in the web app lists both the notes it links to and the notes that link to it.

A link also says which way the two notes depend on each other. Normally the note with the link builds on the note it links to, as in "by `#lin[Fubini's theorem]`" (Typst), "`[Fubini's theorem][li]`" (Markdown) or "`\li{Fubini's theorem}`" (LaTeX). To say the linked note builds on this one instead ("used in …"), write `#lin(rel: "dependent")[the chain rule]`, `[the chain rule][li:dependent]`, or `\li[dependent]{the chain rule}`. To say neither builds on the other ("compare …", "see also …"), write `#lin(rel: "related")[Riemann sums]`, `[Riemann sums][li:related]`, or `\li[related]{Riemann sums}`. Which way a link points decides which cards wait for which when `new_after_linked_notes` or `reviews_after_linked_notes` is on, the order new notes are learned in, what `prerequisite_of` and `dependent_of` searches follow, and the arrows of the note graph, where related links are dotted and have none. `link_relation=dependent` finds the notes with such a link.

New notes are learned in the order they were created, except that a note's prerequisites come first, even when they were created after it, as notes imported together often are (see "The order notes are learned in" on `spares_core::config::QueueConfig`). A prerequisite moves to just before the first note that needs it, and every other note keeps its place, since notes written one after another often build on each other without linking. Notes that link to each other in a loop keep the order they were created in, and `in_link_cycle` finds them: such links are often "see also" links to make `rel: "related"`.

## Parsers

Parsers allow notes to be created in different markup languages. Spares ships with "markdown", "typst" and "latex-note" parsers, which can be customized via config-driven variants (`spares parser add --name <variant> --base <builtin>`, giving the variant its own template directory and syncing across replicas) or extended in Rust (see `spares_core::parsers::impls`). The opt-in "markdown-language-tools" parser adds readings and dictionary lookup for learning languages (see [Language Tools](./language-tools.md)).

## Adapters

Adapters allow spares to interface with different spaced repetition software. Spares ships with an adapter for Anki and for spares itself.

## Scheduling

Cards are scheduled with [FSRS](https://github.com/open-spaced-repetition/fsrs4anki/wiki/ABC-of-FSRS)-7, which targets each card's desired retention (FSRS-6 or older parameters in `fsrs_parameters` schedule with that version instead). Scheduling is set in the collection's [settings](getting_started.md#settings), documented on `spares_core::config::SparesExternalConfig`:

- New cards first go through learning steps, and forgotten cards through relearning steps, as in Anki (`learning_steps`, `relearning_steps`).
- FSRS-7 models memory within a day, so it can bring a card back later the same day outside its steps: an interval under 12 hours is given to the second, at least `fsrs_minimum_interval` (a minute by default), until the card has had `fsrs_maximum_same_day_reviews` reviews that day (5 by default). Set `fsrs_minimum_interval = 43200` to keep intervals to whole days.
- A review's due date is chosen among a few days around the one FSRS proposes, preferring days with fewer cards due, away from the note's other cards, and avoiding easy days (`load_balance`, `disperse_siblings`, `[easy_days]`; see `spares_core::schedulers::placement`).
- The `[queue]` table sets the order cards are shown in (`QueueConfig`), and `new_cards_daily_limit` and `reviews_daily_limit` how many.
- `[queue.presets.<name>]` tables give the cards of notes with some tags, or the cards a search finds (`query`), their own limits, orders, steps and sibling burying, as deck presets do in Anki (`QueuePreset`).
- `[goals.<name>]` tables name a set of cards to know by a date, like an exam's (`Goal`). The Review page shows how each is going at the top (new cards left, today's, the pace and cards stuck in learning, then each milestone and the date to learn all by with the new cards a day it needs, and the new cards left so far and projected), and `spares goal` and the Statistics page show it part by part. A goal's `notes` hold its plan in Markdown, and a milestone's `note` what to do on the day. `goal=may-exam` searches its cards, and `goal="may-exam/prob 1"` a part's. With a `retention`, a card of the goal is never left due after the date with less recall than that on the day.
- A preset with `read_only = true` makes its cards read-only: worth seeing now and then, like a long proof that isn't on the exam, but not recalled. Review shows the answer when asked, as usual, with one rating, Seen, and the card comes back after 1 day, then 2.5 times longer each time, up to 30 days (`read_first_interval`, `read_interval_factor`, `read_maximum_interval`). Seen isn't a lapse, true retention and the optimizer leave it out, and a goal counts its read-only cards apart, out of the new cards left to learn. With the preset's query finding a tag (`query = 'tag="exam:skim"'`), `T` on the Review page tags the card shown (or its note, in Settings) to make it read-only there and then.
- **Workload simulator**: `spares card simulate` and **Statistics → Scheduler** project your collection forward across candidate desired retentions (with optional per-preset breakdown and plain-FSRS baseline) to compare daily review load and study time before changing settings.
- **Card flags**: each card can carry a colored flag (`red`, `orange`, `green`, `blue`, `pink`, `turquoise`, `purple`, matching Anki's 7 flags), set during review, on the Cards page, or with `spares card edit --flag`, and searchable with `c.flag=red`.

Changing these settings only affects cards as they are next rated. To apply them to every card now, run `spares card reschedule`, or click **Reschedule all cards** under Scheduler on the web app's Statistics page. Undoing it (`spares event undo <id>` with the id it prints, or Undo in the web app) restores the cards, not the settings. Cards given a due date by hand, postponed, advanced or moved by a break since their last review keep that due date, unless `reschedule_moved_cards = true`.

Before time away, `spares card break --from 2026-12-20 --days 10 --spread 7` moves the cards due during the break (and overdue ones, if it starts today) onto the 7 days after it, the ones that lose most by waiting first, and adds the break's days to `easy_days.specific_dates`. It shows what it would do and asks first; `--dry-run` only shows it.

Once you have a few hundred reviews, `spares card optimize` (or **Optimize parameters** on the Statistics page) fits FSRS's parameters to your own history, which usually predicts your memory better. `spares card optimize --apply` (or **Apply and reschedule**) saves them and reschedules every card. Undo puts back both the previous parameters and the cards' schedule. After 500 reviews or 30 days since the parameters were last fitted, the Statistics and review pages suggest optimizing again. **Dismiss** hides the suggestion on every browser of the host (and, from a laptop syncing with a server, on the server too) until as many reviews or days have passed again. With the setting `auto_optimize = true`, the root of your sync chain (the host with no `[sync] url`) fits them by itself instead, and the web app offers the new parameters to apply only if they predict your reviews clearly better, on the other hosts too: applying them there applies them on the root, and they come back with the sync. See `spares card reschedule --help` and `spares card optimize --help`.
