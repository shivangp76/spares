use std::path::PathBuf;

use chrono::DateTime;
use chrono::Local;
use chrono::Utc;
use clap::ArgGroup;
use clap::Args;
use clap::Parser;
use clap::Subcommand;
use clap::ValueEnum;
use spares_core::api::tag::DEFAULT_TAG_AUTO_DELETE;
use spares_core::model::CardId;
use spares_core::model::NoteId;
use spares_core::model::Score;
use spares_core::parsers::get_note_info_from_filepath;
use spares_core::schedulers::get_default_scheduler_name;
use spares_core::schema::note::NotesSelector;

use crate::deploy::DeployArgs;
use crate::import::ImportArgs;
use crate::migrate::MigrateArgs;
use crate::review::ReviewArgs;
use crate::review::queue::QueueArgs;
use crate::statistics::Period;
use crate::statistics::Section;
use crate::sync::SyncArgs;
use crate::view::ViewCardArgs;
use crate::view::ViewNoteArgs;

pub(crate) fn get_current_utc_datetime() -> DateTime<Utc> {
    let local_time = Local::now();
    local_time.with_timezone(&Utc)
}

/// Spaced Repetition System
#[derive(Debug, Parser)]
#[command(version, about, long_about = None)]
pub(crate) struct Cli {
    /// The spares host to talk to, such as `https://spares.example.com` (default: the one `spares
    /// login` last logged in to, else the host in `SPARES_ROOT` on this machine)
    #[arg(long, global = true, env = "SPARES_HOST")]
    pub(crate) host: Option<String>,

    #[command(subcommand)]
    pub(crate) command: Commands,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Commands {
    /// Manage note parsers and templates
    #[command(arg_required_else_help = true)]
    Parser(ParserArgs),
    /// Manage tags and filtered tags
    #[command(arg_required_else_help = true)]
    Tag(TagArgs),
    /// Create, edit, search, export, and generate notes
    #[command(arg_required_else_help = true)]
    Note(NoteArgs),
    /// Review, search, reschedule, and inspect cards
    #[command(arg_required_else_help = true)]
    Card(CardArgs),
    /// Inspect links between notes
    #[command(arg_required_else_help = true)]
    Link(LinkArgs),
    /// Import notes data from file
    Import(ImportArgs),
    /// Sync with a spares server
    ///
    /// Notes are synced with Anki through the notes repository's `anki` branch instead (`spares
    /// vcs refresh anki`).
    #[command(arg_required_else_help = true)]
    Sync(SyncArgs),
    /// Import a collection from another program once, with its review history
    ///
    /// For Anki: adds the fields spares reads (`Keywords`, `SparesId`, `SparesParserName`) to its
    /// `Basic` note type through `AnkiConnect`, so Anki must be open, then creates a spares note
    /// from each of its notes in the database at `ANKI_DB_PATH`, replays their reviews, and writes
    /// each note's spares id into its `SparesId` field. Run it once: afterwards, changes on either
    /// side are synced through the notes repository's `anki` branch (`spares vcs refresh anki`),
    /// and running it again would create the notes again.
    Migrate(MigrateArgs),
    /// Search and inspect note keywords
    #[command(arg_required_else_help = true)]
    Keyword(KeywordArgs),
    /// Undo, redo, and inspect collection events
    #[command(arg_required_else_help = true)]
    Event(EventArgs),
    /// Save searches by name, which `spares note search --saved` and `spares card search --saved`
    /// run, and the web app lists on its notes and cards pages
    ///
    /// Saved searches are stored in the collection and sync across devices.
    #[command(arg_required_else_help = true)]
    SavedSearch(SavedSearchArgs),
    /// Show and change the collection's settings, as the web app's Settings page does
    ///
    /// The collection's settings (limits, steps, FSRS, the queue and its presets, leeches, goals,
    /// easy days, ...) are kept in the collection and sync with it, so they can be changed from any
    /// device. This machine's settings (`[sync]`, `audio_player`, `tts_command`,
    /// `render_browser_parsers`) stay in its `config.toml`. A change can be undone with `spares
    /// event undo`. The settings are documented on `spares_core::config::SparesExternalConfig`.
    #[command(arg_required_else_help = true)]
    Config(ConfigArgs),
    /// Show how the goals of the settings (`[goals.<name>]`) are going
    ///
    /// For each goal, and each of its parts: how many cards are new, learning and learned, how many
    /// were first studied today and how many were left in their steps for a week, how many new
    /// cards a day learn the rest by its `learned_by` date, when the pace of the last two weeks
    /// would and when today's limits would, how well its cards would be recalled on the day without
    /// another review, the cards learned and reviewed in each of the last 8 weeks, and the new cards
    /// left week by week, so far and projected. `--notes` adds the goal's plan, its `notes`.
    Goal(GoalArgs),
    /// Deploy spares to a VPS as a host, the root of your collection's sync chain, and make this
    /// machine's host sync with it
    ///
    /// spares is built here, from the checkout of the spares repository this runs in (or else the
    /// one this binary was built from), as it is, and uploaded: the server needs neither the
    /// memory and disk to build it nor access to GitHub (which IPv6-only servers lack). Building
    /// needs zig, cargo-zigbuild (`cargo install --locked cargo-zigbuild`), LLVM (clang and
    /// llvm-ar) and bun.
    #[command(arg_required_else_help = true)]
    Deploy(DeployArgs),
    /// Keep notes in a git (or jj) repository synced with spares by push and fetch
    #[command(arg_required_else_help = true)]
    Vcs(VcsArgs),
    /// Run a spares host: create one, add accounts, import a collection
    ///
    /// These work on the host's root directory directly, so they need no login: whoever can read
    /// it is the host's admin.
    #[command(arg_required_else_help = true)]
    Host(spares_server::host::admin::HostArgs),
    /// Dictionaries for looking words up from the cards of the `markdown-language-tools` parser
    ///
    /// Each user imports their own on their host, as Yomitan dictionary zips.
    #[cfg(feature = "language-tools")]
    #[command(arg_required_else_help = true)]
    LanguageTools(crate::language_tools::LanguageToolsArgs),
    /// Log in to a host, keeping a device token for it (see `spares logout`)
    Login(crate::login::LoginArgs),
    /// Forget and revoke this machine's token for a host
    Logout(crate::login::LogoutArgs),
}

#[derive(Args, Debug)]
pub(crate) struct ParserArgs {
    #[command(subcommand)]
    pub(crate) command: ParserCommands,
}

#[derive(Debug, Subcommand)]
pub(crate) enum ParserCommands {
    /// Add a parser
    Add {
        #[arg(short, long)]
        name: String,
        /// Built-in parser this custom parser inherits syntax and rendering from (e.g. `latex-note`, `typst`, `markdown`)
        #[arg(long)]
        base: Option<String>,
        /// JSON configuration object stored in `parser.config` (merged with `--base` if both are given)
        #[arg(long)]
        config: Option<String>,
    },
    /// Edit a parser
    Edit {
        id: i64,
        #[arg(short, long, required_unless_present_any = ["base", "config"])]
        name: Option<String>,
        /// Built-in parser this custom parser inherits syntax and rendering from
        #[arg(long)]
        base: Option<String>,
        /// JSON configuration object stored in `parser.config`
        #[arg(long)]
        config: Option<String>,
    },
    /// Delete a parser
    Delete { id: i64 },
    /// Get a parser
    Get { id: i64 },
    /// List parsers
    List {
        #[arg(short, long)]
        page: Option<usize>,
        #[arg(short, long)]
        limit: Option<usize>,
    },
    /// Write a parser's default template to its file in this machine's collection, to edit it
    ///
    /// Until then, the parser uses its default, which changes with spares. Prints the file's path.
    /// A template that already has a file is left as it is.
    Template {
        /// The parser's name, e.g. `markdown`
        name: String,
        #[arg(value_enum, default_value_t = TemplateKind::Note)]
        kind: TemplateKind,
    },
}

/// See `spares_core::parsers::TemplateType`
#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum TemplateKind {
    /// Notes' files, and cards' without a card template
    Note,
    Card,
    /// Exported notes
    Export,
}

#[derive(Args, Debug)]
pub(crate) struct TagArgs {
    #[command(subcommand)]
    pub(crate) command: TagCommands,
}

#[derive(Debug, Subcommand)]
#[allow(clippy::option_option)]
pub(crate) enum TagCommands {
    /// Add a tag
    Add {
        #[arg(short, long)]
        name: String,
        #[arg(short, long, default_value = "")]
        description: String,
        #[arg(short, long)]
        query: Option<String>,
        #[arg(short, long, default_value_t = DEFAULT_TAG_AUTO_DELETE, action = clap::ArgAction::Set)]
        auto_delete: bool,
        /// For a filtered tag, whether rating its cards while studying it reschedules them. Pass
        /// `--reschedule false` to cram without changing when cards are next due: the ratings
        /// count as crams in `spares card stats` and `spares card history`, apart from reviews.
        #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
        reschedule: bool,
    },
    /// Edit a tag
    Edit {
        /// ID of the tag to modify
        #[arg(
            long,
            required_unless_present = "tag_name",
            conflicts_with = "tag_name"
        )]
        id: Option<i64>,
        /// Name of the tag to modify
        #[arg(long, required_unless_present = "id", conflicts_with = "id")]
        tag_name: Option<String>,
        /// New name. The tags under the tag are renamed too, so renaming `math` to `maths` also
        /// renames `math:calculus` to `maths:calculus`.
        #[arg(short, long)]
        name: Option<String>,
        #[arg(short, long)]
        description: Option<String>,
        #[arg(short, long)]
        query: Option<Option<String>>,
        #[arg(short, long)]
        auto_delete: Option<bool>,
        /// For a filtered tag, whether rating its cards while studying it reschedules them
        #[arg(long)]
        reschedule: Option<bool>,
        /// Rebuild the tag's dynamic membership instead of patching it
        #[arg(
            long,
            default_value_t = false,
            conflicts_with_all = ["name", "description", "query", "auto_delete", "reschedule"]
        )]
        rebuild: bool,
    },
    /// Delete a tag
    Delete { id: i64 },
    /// Get a tag by id or name
    Get {
        #[arg(short, long, required_unless_present = "name", conflicts_with = "name")]
        id: Option<i64>,
        #[arg(short, long, required_unless_present = "id", conflicts_with = "id")]
        name: Option<String>,
        /// Output format (JSON is the default)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
    /// List tags
    List {
        #[arg(short, long)]
        page: Option<usize>,
        #[arg(short, long)]
        limit: Option<usize>,
        /// Display results in long format (default)
        #[arg(long, conflicts_with_all = ["short", "tree"])]
        long: bool,
        /// Display results in short format
        #[arg(long, conflicts_with_all = ["long", "tree", "output_format", "json"])]
        short: bool,
        /// Display results as a tree
        #[arg(long, conflicts_with_all = ["long", "short", "output_format", "json"])]
        tree: bool,
        /// Output format (`json`)
        #[arg(long, conflicts_with_all = ["short", "tree"])]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long, conflicts_with_all = ["short", "tree"])]
        json: bool,
    },
}

#[derive(Args, Debug)]
pub(crate) struct NoteArgs {
    #[command(subcommand)]
    pub(crate) command: NoteCommands,
}

#[derive(Debug, Subcommand)]
pub(crate) enum NoteCommands {
    /// Add a note
    Add {
        #[arg(short, long)]
        data: String,
        #[arg(short, long)]
        parser_id: i64,
        #[arg(short, long, default_value = "")]
        keywords: String,
        #[arg(short, long, value_delimiter = ' ', num_args = 1..)]
        tags: Vec<String>,
        #[arg(short, long, default_value_t = false)]
        is_suspended: bool,
        /// JSON object to set as the note's custom data (initial value on create)
        #[arg(long, value_name = "JSON")]
        custom_data: Option<String>,
    },
    /// Edit a note
    Edit {
        #[command(flatten)]
        selector: NotesSelectorLocal,
        #[arg(short, long)]
        data: Option<String>,
        #[arg(short, long)]
        parser_id: Option<i64>,
        #[arg(short, long)]
        keywords: Option<String>,
        #[arg(long, value_delimiter = ' ', num_args = 1..)]
        tags_to_remove: Option<Vec<String>>,
        #[arg(long, value_delimiter = ' ', num_args = 1..)]
        tags_to_add: Option<Vec<String>>,
        #[arg(long, default_value_t = false)]
        remove_all_tags: bool,
        /// JSON object to set as the note's custom data (full replace on edit)
        #[arg(long, value_name = "JSON")]
        custom_data: Option<String>,
    },
    /// Delete a note
    Delete {
        #[command(flatten)]
        selector: NotesSelectorLocal,
    },
    /// Get a note
    Get {
        id: NoteId,
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
    /// List notes
    List {
        #[arg(short, long)]
        page: Option<usize>,
        #[arg(short, long)]
        limit: Option<usize>,
        /// Display notes as a graph
        #[arg(long, conflicts_with_all = ["output_format", "json"])]
        graph: bool,
        /// Output format (`json`)
        #[arg(long, conflicts_with = "graph")]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long, conflicts_with = "graph")]
        json: bool,
    },
    /// View notes matching a search query
    View(ViewNoteArgs),
    /// Search for notes
    Search(SearchArgs),
    /// Export notes matching a query
    Export(ExportArgs),
    /// Generate note and card files
    Generate(GenerateArgs),
}

#[derive(Args, Debug)]
pub(crate) struct VcsArgs {
    #[command(subcommand)]
    pub(crate) command: VcsCommands,
}

#[derive(Debug, Subcommand)]
pub(crate) enum VcsCommands {
    /// Keep notes in a git (or jj) repository you push to, instead of syncing local files
    ///
    /// Spares writes notes to a repository it commits to (`notes.git` in the collection's directory),
    /// and your notes directory becomes a clone of it. Fetch to get changes made in spares; push
    /// to `main` to import your changes. The server must be running. Rerunning continues an
    /// interrupted setup.
    ///
    /// The old notes directory is kept as `notes.pre-vcs-<time>`. Notes you had edited without
    /// syncing are put in their own commit (the `pre-vcs-local-edits` branch, or a jj change), which
    /// is printed. A file can also differ because spares changed the note without rewriting it (an
    /// undo, a tag rename), and pushing such a file would revert that change, so review them before
    /// pushing them. Other files from the old directory are copied into the clone as untracked
    /// files. Delete the old directory once you are done.
    ///
    /// See "Notes as a git or jj repository" in the manual's Workflows page for using the clone.
    Init {
        /// Make the notes directory a jj repository colocated with git
        #[arg(long)]
        jj: bool,
        /// Only rewrite the push hooks and jj aliases, e.g. after reinstalling spares or changing
        /// its address
        #[arg(long)]
        repair_hooks: bool,
    },
    /// Compare the notes repository with the database
    Check {
        /// Rewrite note files that differ from the database, and commit them
        #[arg(long)]
        fix: bool,
    },
    /// Update an adapter's branch in the notes repository with its notes, so it can be fetched
    ///
    /// The branch is named after the adapter, e.g. `anki`, and pushing to it writes to the
    /// adapter. For `anki`: reads Anki through `AnkiConnect` while Anki is open, and otherwise from
    /// `ANKI_DB_PATH`. Only notes of Anki's `Basic` note type with a `SparesId` field are on the
    /// branch. See "Syncing notes with Anki" in the manual's Workflows page.
    Refresh { adapter: VcsAdapter },
    /// Show changed notes as source diff, old render and new render, in the browser
    ///
    /// Run by jj as a diff tool, through the `jj rd` alias that `spares vcs init --jj` adds, so
    /// it takes `jj diff`'s arguments: `jj rd`, `jj rd -r 'main..@'`, `jj rd --from X --to Y
    /// <paths>`. jj copies the changed files of each side into the directories LEFT (old) and
    /// RIGHT (new) and deletes them afterwards, so the page holds everything it shows. With git:
    /// `git difftool --dir-diff -x 'spares vcs render-diff'`. The server renders the notes, so it
    /// must be running. Notes that don't compile are shown on the page and don't fail the command.
    #[command(hide = true)]
    RenderDiff {
        /// The old side's files
        left: PathBuf,
        /// The new side's files
        right: PathBuf,
        /// Where to write the page. Default: a new file in the collection's cache.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Only print the page's path
        #[arg(long)]
        no_open: bool,
    },
    /// Run by the notes repository's git hooks
    #[command(hide = true)]
    Hook {
        phase: VcsHookPhase,
        args: Vec<String>,
    },
}

/// An adapter with a branch in the notes repository, named after it
#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum VcsAdapter {
    Anki,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum VcsHookPhase {
    PreReceive,
    /// Per pushed ref, after git received the objects and before it moves the ref
    Update,
    PushToCheckout,
    PostReceive,
}

#[derive(Args, Debug)]
pub(crate) struct CardArgs {
    #[command(subcommand)]
    pub(crate) command: CardCommands,
}

#[derive(Debug, Subcommand)]
pub(crate) enum CardCommands {
    /// Edit a card
    Edit {
        #[command(flatten)]
        selector: CardsSelectorLocal,
        #[arg(short, long)]
        desired_retention: Option<f64>,
        #[arg(short, long)]
        special_state: Option<SpecialStateLocal>,
        #[arg(long)]
        due: Option<DateTime<Utc>>,
        /// Card-level colored flag: none, red, orange, green, blue, pink, turquoise or purple
        #[arg(long)]
        flag: Option<spares_core::model::CardFlag>,
        /// Tags to take from the cards themselves (not from their notes)
        #[arg(long, value_delimiter = ' ', num_args = 1..)]
        tags_to_remove: Option<Vec<String>>,
        /// Tags to give the cards themselves rather than their notes. A note file shows them on
        /// the card's first cloze, as `tag:` (`rtag:` for the reverse card of an `r:` cloze).
        #[arg(long, value_delimiter = ' ', num_args = 1..)]
        tags_to_add: Option<Vec<String>>,
        /// Take all of the cards' own tags first (their notes keep theirs)
        #[arg(long, default_value_t = false)]
        remove_all_tags: bool,
    },
    /// Get a card by id or note id
    Get {
        #[arg(
            short,
            long,
            required_unless_present = "note_id",
            conflicts_with = "note_id"
        )]
        id: Option<i64>,
        #[arg(short, long, required_unless_present = "id", conflicts_with = "id")]
        note_id: Option<NoteId>,
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
    /// List cards
    List {
        #[arg(short, long)]
        page: Option<usize>,
        #[arg(short, long)]
        limit: Option<usize>,
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
    /// Show a card's review log and totals (card info)
    Reviews {
        id: CardId,
        /// Print the review log as JSON
        #[arg(long)]
        json: bool,
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
    },
    /// View cards matching a search query (opens card backs)
    View(ViewCardArgs),
    /// Search for cards
    Search(SearchArgs),
    /// Study cards
    Review(ReviewArgs),
    /// Show the review queue for today
    Queue(QueueArgs),
    /// Advance cards (review material ahead of time)
    Advance(AdvanceArgs),
    /// Postpone cards (delay reviews)
    Postpone(PostponeArgs),
    /// Take a break from reviews: move the cards due before it ends to the days after it
    ///
    /// Every card in review that is due before the break ends is moved onto the `--spread` days
    /// after it, and so is every overdue card if the break starts today. Suspended and buried
    /// cards, cards in learning steps, and cards due before a break that starts later are left
    /// alone. The cards that lose the most recall by waiting get the first days. Load balancing,
    /// easy days and sibling dispersal decide among the days as they do when rating.
    ///
    /// The break's days are also added to the setting `easy_days.specific_dates`, so cards
    /// rated before it are kept out of it where their fuzz range allows, and rescheduling keeps
    /// the moved cards where the break put them (see `reschedule_moved_cards`).
    ///
    /// It first prints how many cards it would move, the busiest day after the break, and how
    /// much the cards' predicted recall falls, and asks for confirmation. `spares event undo` puts
    /// the cards back, but leaves the easy days.
    Break(BreakArgs),
    /// Recompute every card's memory state and due date from its review history (run after
    /// changing the scheduler, its parameters, learning steps or easy days)
    ///
    /// Changing these settings only affects cards as they are next rated. This applies the change
    /// to every card now: it replays each card's review history to recompute its memory state,
    /// then places it again with the load balancing, sibling dispersal and easy days settings.
    /// Suspended and buried cards are included and keep their state.
    ///
    /// Cards moved since their last review (given a due date by hand, postponed, advanced or moved
    /// past a break) keep their due date, and the others are placed around them. Their memory
    /// state is still recomputed. Set `reschedule_moved_cards = true` (`spares config set reschedule_moved_cards true`) to move
    /// them too.
    ///
    /// It always reschedules every card; there is no `--query`. Cards are placed one at a time,
    /// each seeing the due dates already given to the others, so rescheduling only some of them
    /// would leave the load spread across days unbalanced.
    ///
    /// It changes every card, so it asks for confirmation. It prints the event that logs the cards
    /// it changed: `spares event undo --event-id <id>` restores them (a plain `spares event undo`
    /// skips it), but not the settings that called for it.
    Reschedule(RescheduleArgs),
    /// Fit the scheduler's parameters to your review history and compare them with the current
    /// ones. Use `--apply` to save them and reschedule every card.
    ///
    /// Once you have a few hundred reviews, parameters fitted to your own history usually predict
    /// your memory better than the defaults. This prints the fitted parameters next to two
    /// measures of how well each set predicts the reviews you actually did, where lower is better:
    /// the log loss, and the RMSE between predicted and actual recall rates. Only reviews on a
    /// later day than the card's previous review count, and cards whose history was cut short by
    /// an import are skipped. Without `--apply`, it does not change anything.
    ///
    /// With `--apply`, the parameters are saved to the setting `fsrs_parameters` only if they
    /// predict your reviews better than the current ones, and every card is rescheduled. Like
    /// `spares card reschedule`, it asks for confirmation; undoing the printed events restores
    /// the cards and parameters it changed. Optimizing again every month or so keeps the
    /// parameters in step with your history.
    Optimize(OptimizeArgs),
    /// Simulate future review workload across candidate desired retentions
    ///
    /// Projects the collection's own cards forward N days using the configured FSRS parameters,
    /// daily limits, easy days, load balancing, sibling burying, linked-note gating, and empirical
    /// review durations.
    Simulate(SimulateArgs),
    /// Recommend learning and relearning steps from how quickly cards are forgotten in them
    ///
    /// Like fsrs4anki-helper's Steps Stats. Each review in a step is paired with the card's next
    /// review, if it came within a day, and grouped by what came before: a new card's first rating
    /// of Again, Hard or Good, Again then Good, or a lapse. Each group is fitted the stability whose
    /// forgetting curve best predicts which of the next reviews were recalled. A step is the time it
    /// takes recall to fall to the cards' desired retention:
    ///
    /// - first learning step: after Again
    /// - second learning step: the shortest of Again then Good, Good, and twice Hard less the first
    ///   step (Hard waits halfway between the first two steps)
    /// - relearning step: after a lapse
    ///
    /// Steps are set per preset, so this looks at one preset's cards at a time. Groups with fewer
    /// than 100 reviews recommend nothing. It changes nothing: set the steps with `spares config` or on the web app's Settings page.
    Steps(StepsArgs),
    /// Forget cards (reset scheduling, keep review logs)
    Forget(ForgetCardArgs),
    /// Unbury all cards
    Unbury {
        #[arg(short, long)]
        query: Option<String>,
    },
    /// Get leeches (cards that are frequently forgotten)
    Leeches {
        #[arg(short, long, env = "SPARES_SCHEDULER", default_value = get_default_scheduler_name())]
        scheduler_name: String,
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
    /// Studying statistics
    #[command(alias = "stats")]
    Statistics(StatisticsArgs),
    /// Review heatmap of the past weeks, with streaks and daily average
    History {
        /// Number of weeks to show. Defaults to as many as fit in the terminal, up to a year.
        #[arg(short, long)]
        weeks: Option<usize>,
        /// Print the review count of each day as JSON
        #[arg(long)]
        json: bool,
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
    },
}

#[derive(Args, Debug)]
pub(crate) struct LinkArgs {
    #[command(subcommand)]
    pub(crate) command: LinkCommands,
}

#[derive(Debug, Subcommand)]
pub(crate) enum LinkCommands {
    /// List note links, only showing links with a score below the threshold
    List {
        /// Only notes with scores below this will be returned
        #[arg(short, long)]
        score_threshold: Score,
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, ValueEnum)]
pub(crate) enum SpecialStateLocal {
    None,
    Suspended,
    Buried,
    // This is not allowed.
    // SchedulerBuried,
}

#[derive(Debug, Parser)]
#[command(group(
    ArgGroup::new("filter")
        .args(&["ids", "files", "query"])
        .required(true)
))]
pub(crate) struct NotesSelectorLocal {
    #[arg(long, value_delimiter = ' ', num_args = 1..)]
    pub(crate) ids: Option<Vec<NoteId>>,
    #[arg(short, long, num_args = 1..)]
    pub(crate) files: Option<Vec<PathBuf>>,
    #[arg(short, long)]
    pub(crate) query: Option<String>,
}

#[derive(Debug, Parser)]
#[command(group(
    ArgGroup::new("filter")
        .args(&["ids", "query"])
        .required(true)
))]
pub(crate) struct CardsSelectorLocal {
    #[arg(long, value_delimiter = ' ', num_args = 1..)]
    pub(crate) ids: Option<Vec<CardId>>,
    #[arg(short, long)]
    pub(crate) query: Option<String>,
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Args, Debug)]
pub(crate) struct GenerateArgs {
    #[arg(short, long)]
    pub(crate) query: Option<String>,
    #[arg(short, long)]
    pub(crate) overridden_output_raw_dir: Option<PathBuf>,
    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    pub(crate) include_linked_notes: bool,
    #[arg(short, long, default_value_t = true, action = clap::ArgAction::Set)]
    pub(crate) include_cards: bool,
    #[arg(short, long, default_value_t = false)]
    pub(crate) render: bool,
    #[arg(short, long, default_value_t = false)]
    pub(crate) force_render: bool,
    /// Skip the confirmation prompt asked when there is no notes repository, as the files are
    /// written over the ones you edit
    #[arg(short, long)]
    pub(crate) yes: bool,
}

#[derive(Args, Debug)]
pub(crate) struct StatisticsArgs {
    #[arg(short, long, env = "SPARES_SCHEDULER", default_value = get_default_scheduler_name())]
    pub(crate) scheduler_name: String,
    #[arg(short, long, default_value_t = get_current_utc_datetime())]
    pub(crate) date: DateTime<Utc>,
    /// Only the cards matching this search query, and their reviews, e.g. `tag=languages`
    #[arg(short, long)]
    pub(crate) query: Option<String>,
    /// The days the reviews, hourly breakdown, answer buttons and added cards cover, today
    /// included, or `all`
    #[arg(short, long, default_value = "30")]
    pub(crate) period: Period,
    /// The days the forecast covers, today included
    #[arg(short, long, default_value_t = 30)]
    pub(crate) forecast_days: u32,
    /// Only these sections, in the statistics page's order. Defaults to all of them.
    #[arg(long = "section", value_enum, num_args = 1..)]
    pub(crate) sections: Vec<Section>,
    /// Print the statistics as JSON: `statistics` (today's), `graphs` and `history` (the
    /// calendar's), each only when a section asked for needs it
    #[arg(long)]
    pub(crate) json: bool,
}

#[derive(Args, Debug)]
pub(crate) struct ExportArgs {
    pub(crate) query: String,
    #[arg(short, long, visible_alias = "output")]
    pub(crate) output_dir: PathBuf,
    /// Export the notes to share with someone else: another collection imports them as new notes,
    /// and what is private or only means something here is left out, such as notes tagged
    /// `private` (see `spares_core::api::note::export`). Without this, importing the file updates
    /// the notes in this collection.
    #[arg(long)]
    pub(crate) share: bool,
    /// With `--share`, write the notes' files and their media into one zip, named by
    /// `--output-dir`, such as `-o shared.zip`, to send as one file. `spares import` and the web
    /// app import it.
    #[arg(long, requires = "share")]
    pub(crate) zip: bool,
    /// Export the cards for another program instead: `csv` for each card's front, back, tags, due
    /// date and interval, or `apkg` for an Anki package with a Cloze note per card. `--output-dir`
    /// names the file, such as `-o cards.apkg`. Links between notes stay as text, and the export
    /// says how many. See `spares_core::api::note::export_cards`.
    #[arg(long, value_parser = ["csv", "apkg"], conflicts_with_all = ["share", "zip"])]
    pub(crate) format: Option<String>,
    /// With `--format apkg`, keep each card's schedule and reviews, so Anki carries them on.
    /// Without it, every card is new in Anki.
    #[arg(long, requires = "format")]
    pub(crate) with_history: bool,
}

#[derive(Debug, Parser)]
#[command(group(
    ArgGroup::new("target")
        .args(&["ids", "query"])
        .required(true)
))]
pub(crate) struct ForgetCardArgs {
    #[arg(long, value_delimiter = ' ', num_args = 1..)]
    pub(crate) ids: Option<Vec<i64>>,
    #[arg(short, long)]
    pub(crate) query: Option<String>,
}

#[derive(Args, Debug)]
pub(crate) struct AdvanceArgs {
    /// Number of cards to advance
    pub(crate) count: u32,
    #[arg(short, long, env = "SPARES_SCHEDULER", default_value = get_default_scheduler_name())]
    pub(crate) scheduler_name: String,
    #[arg(short, long)]
    pub(crate) query: Option<String>,
}

#[derive(Args, Debug)]
pub(crate) struct PostponeArgs {
    /// Number of cards to postpone
    pub(crate) count: u32,
    #[arg(short, long, env = "SPARES_SCHEDULER", default_value = get_default_scheduler_name())]
    pub(crate) scheduler_name: String,
    #[arg(short, long)]
    pub(crate) query: Option<String>,
}

#[derive(Args, Debug)]
pub(crate) struct BreakArgs {
    /// The first day of the break, as `2026-12-20`. Defaults to today.
    #[arg(long)]
    pub(crate) from: Option<chrono::NaiveDate>,
    /// How many days the break lasts
    #[arg(long)]
    pub(crate) days: u32,
    /// How many days after the break to spread the moved cards over
    #[arg(long)]
    pub(crate) spread: u32,
    #[arg(short, long, env = "SPARES_SCHEDULER", default_value = get_default_scheduler_name())]
    pub(crate) scheduler_name: String,
    /// Only print what the break would do
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// Skip the confirmation prompt
    #[arg(short, long)]
    pub(crate) yes: bool,
}

// There is no `--query`: rescheduling places cards one at a time against the due dates of every
// other card, so rescheduling only some of them would leave the load spread across days
// unbalanced. Settings also apply to all cards, so all cards are rescheduled.
#[derive(Args, Debug)]
pub(crate) struct RescheduleArgs {
    #[arg(short, long, env = "SPARES_SCHEDULER", default_value = get_default_scheduler_name())]
    pub(crate) scheduler_name: String,
    /// Skip the confirmation prompt
    #[arg(short, long)]
    pub(crate) yes: bool,
}

#[derive(Args, Debug)]
pub(crate) struct OptimizeArgs {
    #[arg(short, long, env = "SPARES_SCHEDULER", default_value = get_default_scheduler_name())]
    pub(crate) scheduler_name: String,
    /// Save the optimized parameters to the config if they predict your reviews better than the
    /// current ones, then reschedule every card
    #[arg(short, long)]
    pub(crate) apply: bool,
    /// Skip the confirmation prompt for `--apply`
    #[arg(short, long)]
    pub(crate) yes: bool,
}

#[derive(Args, Debug)]
pub(crate) struct SimulateArgs {
    #[arg(short, long, env = "SPARES_SCHEDULER", default_value = get_default_scheduler_name())]
    pub(crate) scheduler_name: String,
    /// Comma-separated desired retentions in [0.70, 0.99]
    #[arg(long, value_delimiter = ',', default_values_t = vec![0.85, 0.90, 0.95])]
    pub(crate) retention: Vec<f64>,
    /// Days to simulate forward (1..=3650)
    #[arg(long, default_value_t = 365)]
    pub(crate) days: u32,
    /// Restrict simulation to one preset (`[queue.presets.<name>]`)
    #[arg(long)]
    pub(crate) preset: Option<String>,
    /// Show a per-preset breakdown under each retention
    #[arg(long, default_value_t = false)]
    pub(crate) per_preset: bool,
    /// Optional synthetic new cards added per day on top of existing new cards
    #[arg(long)]
    pub(crate) new_cards_per_day: Option<u32>,
    /// Also run plain `fsrs::simulate` to compare against spares' load balancing and link gating
    #[arg(long, default_value_t = false)]
    pub(crate) plain_fsrs: bool,
    /// Print the raw simulation response as JSON
    #[arg(long, default_value_t = false)]
    pub(crate) json: bool,
}

#[derive(Args, Debug)]
pub(crate) struct StepsArgs {
    /// The preset (`[queue.presets.<name>]`) whose cards to look at. Without it, the cards that use
    /// no preset, which have the top-level steps.
    #[arg(short, long)]
    pub(crate) preset: Option<String>,
    /// Only cards first reviewed in the last this many days, and lapses in them. 0 for all time.
    #[arg(short, long, default_value_t = 365)]
    pub(crate) days: u32,
}

#[derive(Args, Debug)]
pub(crate) struct UndoArgs {
    /// Event ID to undo. If not provided, undoes the latest event.
    #[arg(short, long)]
    pub(crate) event_id: Option<i64>,
    /// If true, undo all events in the same group as the specified event
    #[arg(short, long, default_value_t = false)]
    pub(crate) undo_group: bool,
}

#[derive(Args, Debug)]
pub(crate) struct RedoArgs {
    /// Undo event ID to redo. If not provided, redoes the latest undo, unless an action was taken
    /// after it.
    #[arg(short, long)]
    pub(crate) event_id: Option<i64>,
    /// If true, redo all undo events in the same group as the specified event
    #[arg(short, long, default_value_t = false)]
    pub(crate) redo_group: bool,
}

#[derive(Args, Debug)]
pub(crate) struct GoalArgs {
    /// Only the goal with this name
    pub(crate) name: Option<String>,
    /// Print each goal's `notes` too, its plan, after its report
    #[arg(long)]
    pub(crate) notes: bool,
    /// Print the status as JSON
    #[arg(long)]
    pub(crate) json: bool,
    /// Output format (`json`)
    #[arg(long)]
    pub(crate) output_format: Option<JsonOutputFormat>,
}

#[derive(Args, Debug)]
pub(crate) struct ConfigArgs {
    #[command(subcommand)]
    pub(crate) command: ConfigCommands,
}

#[derive(Subcommand, Debug)]
pub(crate) enum ConfigCommands {
    /// Print the collection's settings as written, comments included
    Show {
        /// Every setting in effect instead, defaults included
        #[arg(long)]
        all: bool,
    },
    /// Print one setting's value in effect, such as `new_cards_daily_limit` or
    /// `queue.review_order`
    Get { key: String },
    /// Set a setting to a TOML value, such as `spares config set new_cards_daily_limit 15` or
    /// `spares config set queue.review_order '"retrievability"'`
    Set {
        key: String,
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
    /// Remove a setting, so it takes its default
    Unset { key: String },
    /// Edit the collection's settings in `$VISUAL` or `$EDITOR`, saved once they are valid
    Edit,
}

#[derive(Args, Debug)]
pub(crate) struct SavedSearchArgs {
    #[command(subcommand)]
    pub(crate) command: SavedSearchCommands,
}

#[derive(Subcommand, Debug)]
pub(crate) enum SavedSearchCommands {
    /// List the saved searches, one per line, as `name<TAB>query`
    List,
    /// Save a search, replacing the one with the same name
    Save { name: String, query: String },
    /// Delete a saved search
    Delete { name: String },
}

#[derive(Args, Debug)]
pub(crate) struct KeywordArgs {
    #[command(subcommand)]
    pub(crate) command: KeywordCommands,
}

#[derive(Args, Debug)]
pub(crate) struct EventArgs {
    #[command(subcommand)]
    pub(crate) command: EventCommands,
}

#[derive(Debug, Subcommand)]
pub(crate) enum EventCommands {
    /// Get the latest note-mutation event id (monotonically increasing; for change detection)
    Latest,
    /// Undo an event
    Undo(UndoArgs),
    /// Redo an undone event
    Redo(RedoArgs),
}

#[derive(Debug, Subcommand)]
pub(crate) enum KeywordCommands {
    /// List all keywords
    List {
        /// Display only deduped keyword strings, one per line
        #[arg(long, conflicts_with_all = ["output_format", "json"])]
        short: bool,
        /// Output format (`json`)
        #[arg(long, conflicts_with = "short")]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long, conflicts_with = "short")]
        json: bool,
    },
    /// Search for a keyword (returns best match)
    Search {
        keyword: String,
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
    /// Search for a keyword and show all matches ranked
    Ranking {
        keyword: String,
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
    /// Get unmatched keywords
    Unmatched {
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
    /// Get keywords associated with more than 1 note
    Duplicate {
        /// Output format (`json`)
        #[arg(long)]
        output_format: Option<JsonOutputFormat>,
        /// Shorthand for `--output-format json`
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, ValueEnum)]
pub(crate) enum JsonOutputFormat {
    Json,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy, ValueEnum)]
pub(crate) enum OutputFormat {
    RawFilepath,
    RenderedFilepath,
    Json,
}

#[derive(Args, Debug)]
#[expect(clippy::struct_excessive_bools)]
pub(crate) struct SearchArgs {
    /// What to print for each result: `raw-filepath`, `rendered-filepath`, or `json`. With a host
    /// that isn't the one on this machine, `rendered-filepath` prints the file's URL on that host,
    /// and `raw-filepath` is an error, since the raw files are on that host's machine.
    #[arg(long, default_value = "raw-filepath")]
    pub(crate) output_format: OutputFormat,
    /// Shorthand for `--output-format json`
    #[arg(long, default_value_t = false)]
    pub(crate) json: bool,
    /// The query, like `tag=spanish c.due<=today`. `--fields` lists the fields it can use, and
    /// `--examples` example queries.
    #[arg(required_unless_present_any = ["fields", "examples", "saved"])]
    pub(crate) query: Option<String>,
    /// Run the search saved under this name (see `spares saved-search`) in place of a query
    #[arg(long, conflicts_with_all = ["query", "fields", "examples"])]
    pub(crate) saved: Option<String>,
    /// List the fields a query can use, with the kind of value each holds and an example
    #[arg(long, conflicts_with_all = ["query", "examples"])]
    pub(crate) fields: bool,
    /// List example queries, each with what it finds
    #[arg(long, conflicts_with_all = ["query", "explain"])]
    pub(crate) examples: bool,
    /// Print how the query was parsed and the SQL it runs, instead of searching
    #[arg(long, conflicts_with = "fields")]
    pub(crate) explain: bool,
}

impl NotesSelectorLocal {
    pub(crate) fn get_notes_selector(self) -> Result<NotesSelector, String> {
        if let Some(ids) = self.ids {
            Ok(NotesSelector::Ids(ids))
        } else if let Some(files) = self.files {
            let notes_filepath_data_res = files
                .into_iter()
                .map(|f| get_note_info_from_filepath(&f))
                .collect::<Result<Vec<_>, _>>();
            match notes_filepath_data_res {
                Ok(note_filepath_data) => {
                    let file_note_ids = note_filepath_data
                        .into_iter()
                        .map(|d| d.note_id)
                        .collect::<Vec<_>>();
                    Ok(NotesSelector::Ids(file_note_ids))
                }
                Err(e) => Err(format!("Failed to parse files: {}", e)),
            }
        } else if let Some(query) = self.query {
            Ok(NotesSelector::Query(query))
        } else {
            Err("should be unreachable by clap conflicts with".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;
    use clap::Parser;

    use super::*;

    #[test]
    fn cli_contract_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn card_get_requires_id_or_note_id() {
        assert!(Cli::try_parse_from(["spares", "card", "get"]).is_err());
        assert!(Cli::try_parse_from(["spares", "card", "get", "--id", "1"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "card", "get", "--note-id", "gir"]).is_ok());
        // Old numeric note ids are rejected.
        assert!(Cli::try_parse_from(["spares", "card", "get", "--note-id", "1"]).is_err());
        assert!(Cli::try_parse_from(["spares", "note", "get", "42"]).is_err());
        assert!(Cli::try_parse_from(["spares", "note", "get", "GIR"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "note", "delete", "--ids", "gir", "giza"]).is_ok());
    }

    #[test]
    fn card_reviews_requires_id() {
        assert!(Cli::try_parse_from(["spares", "card", "reviews"]).is_err());
        assert!(Cli::try_parse_from(["spares", "card", "reviews", "1"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "card", "reviews", "1", "--json"]).is_ok());
    }

    #[test]
    fn card_statistics_parses() {
        let parse = |args: &[&str]| {
            let mut all = vec!["spares", "card", "stats"];
            all.extend(args);
            match Cli::try_parse_from(all).map(|cli| cli.command) {
                Ok(Commands::Card(CardArgs {
                    command: CardCommands::Statistics(args),
                })) => Some(args),
                _ => None,
            }
        };
        let defaults = parse(&[]).unwrap();
        assert_eq!(defaults.period, Period(Some(30)));
        assert_eq!(defaults.forecast_days, 30);
        assert_eq!(defaults.sections, []);
        let args = parse(&[
            "--query",
            "tag=a",
            "--period",
            "all",
            "--forecast-days",
            "90",
            "--section",
            "retention",
            "hourly",
        ])
        .unwrap();
        assert_eq!(args.query.as_deref(), Some("tag=a"));
        assert_eq!(args.period, Period(None));
        assert_eq!(args.sections, [Section::Retention, Section::Hourly]);
        assert!(parse(&["--section", "nope"]).is_none());
        assert!(parse(&["--period", "0"]).is_none());
    }

    #[test]
    fn card_history_parses() {
        assert!(Cli::try_parse_from(["spares", "card", "history"]).is_ok());
        assert!(
            Cli::try_parse_from(["spares", "card", "history", "--weeks", "10", "--json"]).is_ok()
        );
        assert!(Cli::try_parse_from(["spares", "card", "history", "--weeks", "x"]).is_err());
    }

    #[test]
    fn tag_get_requires_id_or_name() {
        assert!(Cli::try_parse_from(["spares", "tag", "get"]).is_err());
        assert!(Cli::try_parse_from(["spares", "tag", "get", "--id", "1"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "tag", "get", "--name", "foo"]).is_ok());
    }

    #[test]
    fn tag_edit_rebuild_accepts_id_or_tag_name() {
        assert!(
            Cli::try_parse_from(["spares", "tag", "edit", "--tag-name", "foo", "--rebuild"])
                .is_ok()
        );
        assert!(Cli::try_parse_from(["spares", "tag", "edit", "--id", "1", "--rebuild"]).is_ok());
    }

    #[test]
    fn card_forget_requires_ids_or_query() {
        assert!(Cli::try_parse_from(["spares", "card", "forget"]).is_err());
        assert!(Cli::try_parse_from(["spares", "card", "forget", "--ids", "1"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "card", "forget", "--query", "foo"]).is_ok());
    }

    #[test]
    fn card_list_parses() {
        let cli = Cli::try_parse_from(["spares", "card", "list"]).unwrap();
        match cli.command {
            Commands::Card(CardArgs {
                command:
                    CardCommands::List {
                        page,
                        limit,
                        output_format,
                        json,
                    },
            }) => {
                assert!(page.is_none());
                assert!(limit.is_none());
                assert!(output_format.is_none());
                assert!(!json);
            }
            _ => panic!("expected card list"),
        }
        let cli = Cli::try_parse_from([
            "spares",
            "card",
            "list",
            "--page",
            "2",
            "--limit",
            "50",
            "--output-format",
            "json",
        ])
        .unwrap();
        match cli.command {
            Commands::Card(CardArgs {
                command:
                    CardCommands::List {
                        page,
                        limit,
                        output_format,
                        json,
                    },
            }) => {
                assert_eq!(page, Some(2));
                assert_eq!(limit, Some(50));
                assert_eq!(output_format, Some(JsonOutputFormat::Json));
                assert!(!json);
            }
            _ => panic!("expected card list"),
        }
        assert!(Cli::try_parse_from(["spares", "card", "list", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "note", "list", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "tag", "list", "--json"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "keyword", "list", "--json"]).is_ok());
        assert!(
            Cli::try_parse_from(["spares", "card", "reviews", "1", "--output-format", "json"])
                .is_ok()
        );
        // `--files` preserves paths containing spaces (no space delimiter)
        let cli = Cli::try_parse_from([
            "spares",
            "note",
            "edit",
            "--files",
            "my note.md",
            "--tags-to-add",
            "math",
        ])
        .unwrap();
        if let Commands::Note(NoteArgs {
            command: NoteCommands::Edit { selector, .. },
        }) = cli.command
        {
            assert_eq!(selector.files, Some(vec![PathBuf::from("my note.md")]));
        } else {
            panic!("expected note edit");
        }
        // `--output` works as an alias for `--output-dir`
        assert!(
            Cli::try_parse_from([
                "spares",
                "note",
                "export",
                "tag=math",
                "--share",
                "--zip",
                "--output",
                "shared.zip"
            ])
            .is_ok()
        );
    }

    #[test]
    fn json_output_and_simulate_flags_parse() {
        assert!(
            Cli::try_parse_from(["spares", "note", "search", "foo", "--output-format", "json"])
                .is_ok()
        );
        assert!(
            Cli::try_parse_from(["spares", "card", "search", "c.due<=today", "--json"]).is_ok()
        );
        assert!(Cli::try_parse_from(["spares", "goal", "--output-format", "json"]).is_ok());
        assert!(
            Cli::try_parse_from([
                "spares",
                "card",
                "simulate",
                "--retention",
                "0.85,0.9,0.95",
                "--days",
                "365",
                "--per-preset",
                "--plain-fsrs",
                "--new-cards-per-day",
                "5",
                "--json",
            ])
            .is_ok()
        );
    }

    #[test]
    fn tag_list_flags_are_mutually_exclusive() {
        assert!(Cli::try_parse_from(["spares", "tag", "list", "--short", "--tree"]).is_err());
        assert!(Cli::try_parse_from(["spares", "tag", "list", "--long", "--short"]).is_err());
        assert!(Cli::try_parse_from(["spares", "tag", "list", "--short"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "tag", "list"]).is_ok());
    }

    #[test]
    fn migrate_parses() {
        let cli = Cli::try_parse_from(["spares", "migrate", "--adapter", "anki"]).unwrap();
        assert!(matches!(
            cli.command,
            Commands::Migrate(MigrateArgs {
                dry_run: false,
                apkg: None,
                ..
            })
        ));
        let cli =
            Cli::try_parse_from(["spares", "migrate", "--adapter", "anki", "--dry-run"]).unwrap();
        assert!(matches!(
            cli.command,
            Commands::Migrate(MigrateArgs {
                dry_run: true,
                apkg: None,
                ..
            })
        ));
        let cli = Cli::try_parse_from([
            "spares",
            "migrate",
            "--apkg",
            "deck.apkg",
            "--no-history",
            "--tag",
            "imported",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Commands::Migrate(MigrateArgs {
                apkg: Some(_),
                no_history: true,
                ..
            })
        ));
        // A profile by name, or the only one
        for (args, expected) in [(&["--profile", "Work"][..], "Work"), (&["--profile"], "")] {
            let cli = Cli::try_parse_from([&["spares", "migrate"], args].concat()).unwrap();
            let Commands::Migrate(MigrateArgs { profile, .. }) = cli.command else {
                panic!("not migrate");
            };
            assert_eq!(profile.as_deref(), Some(expected));
        }
        let both = ["spares", "migrate", "--profile", "--apkg", "deck.apkg"];
        assert!(Cli::try_parse_from(both).is_err());
    }

    #[test]
    fn vcs_parses() {
        assert!(Cli::try_parse_from(["spares", "vcs", "init", "--jj"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "vcs", "check", "--fix"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "vcs", "refresh", "anki"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "vcs", "refresh"]).is_err());
        assert!(Cli::try_parse_from(["spares", "vcs", "refresh", "spares"]).is_err());
        assert!(Cli::try_parse_from(["spares", "vcs", "hook", "update", "a", "b"]).is_ok());
        assert!(Cli::try_parse_from(["spares", "note", "init-vcs"]).is_err());
    }

    #[test]
    fn parser_edit_requires_name() {
        assert!(Cli::try_parse_from(["spares", "parser", "edit", "1"]).is_err());
        assert!(Cli::try_parse_from(["spares", "parser", "edit", "1", "--name", "x"]).is_ok());
        assert!(
            Cli::try_parse_from(["spares", "parser", "edit", "1", "--base", "latex-note"]).is_ok()
        );
        assert!(
            Cli::try_parse_from([
                "spares",
                "parser",
                "edit",
                "1",
                "--config",
                r#"{"base":"typst"}"#,
            ])
            .is_ok()
        );
    }
}
