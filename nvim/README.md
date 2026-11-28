The plugin runs the `spares` CLI, so it needs a `spares` binary on `PATH` (or
set `binary`, below) from the same release as the plugin.

Example setup with Lazy.nvim:
```lua
{
  "shivangp76/spares",
  -- The plugin is in the repository's `nvim/` directory rather than at its root,
  -- so `config` adds that directory to the runtimepath and sources its `plugin/`.
  config = function(plugin, opts)
    local dir = plugin.dir .. "/nvim"
    vim.opt.rtp:append(dir)
    require("lazy.core.loader").packadd(dir)
    require("spares").setup(opts)
  end,
  cmd = { "SparesKeyword", "SparesLinkRelation" },
  -- `ft` matters: keyword completion only runs in buffers the plugin has seen
  -- opened. Without it the plugin stays unloaded until you press one of the
  -- keys below, and completion-as-you-type never starts in that file.
  ft = { "markdown", "pandoc", "tex", "latex", "plaintex", "typst" },
  opts = {
    -- Optional overrides (defaults: `spares` in PATH, and notes dir under SPARES_ROOT)
    -- binary = "spares",
    -- notes_dir = "~/.local/share/spares/users/<id>/notes",
  },
  keys = {
    { "<localleader>sk", function() require("spares").open() end,              desc = "Spares: Open spares note" },
    { "<localleader>sd", "<cmd>SparesLinkRelation dependent<cr>",              desc = "Spares: Mark link dependent" },
    { "<C-x><C-t>",      function() require("spares").complete_tags() end,     desc = "Spares: Complete tag",     mode = "i" },
    { "<C-x><C-k>",      function() require("spares").complete_keywords() end, desc = "Spares: Complete keyword", mode = "i" },
  },
},
```

To use a local clone instead (for example while working on the plugin),
replace `"shivangp76/spares"` and `config` with
`name = "spares", dir = "~/path/to/spares/nvim"`. Lazy loads a directory given
by `dir` as the plugin itself, and calls `setup(opts)` on its own.

## Configuration

`require("spares").setup(opts)` accepts:

- `binary`: path to the `spares` binary (or set `vim.g.spares_binary`; defaults to `spares` on `PATH`).
- `notes_dir`: path to the local notes directory (or set `vim.g.spares_notes_dir`; defaults to the single user's notes directory under `SPARES_ROOT` or `~/.local/share/spares`).

## Link relations

`:SparesLinkRelation dependent` sets the relation of the link under the cursor across all three markup languages:
- Typst: `#lin[X]` becomes `#lin(rel: "dependent")[X]`
- Markdown: `[X][li]` becomes `[X][li:dependent]`
- LaTeX: `\li{X}` becomes `\li[dependent]{X}`

`related` marks a link where neither builds on the other, and `prerequisite` removes the relation qualifier, back to the default. Map it like the others, e.g. `{ "<localleader>sd", "<cmd>SparesLinkRelation dependent<cr>" }`.

## Keyword completion

Keyword completion is opt-in per file: it only runs if the file contained
its parser's `spares: start` comment when it was opened. Add the comment
and reopen the file to enable it.

| Parser                    | Filetypes            | Opt-in comment                                     | Completes inside                                                                    |
| ------------------------- | -------------------- | -------------------------------------------------- | ----------------------------------------------------------------------------------- |
| `markdown`                | markdown, pandoc     | `<!--- spares: start --->`                         | `[...][li]`, `[...][li:dependent]`, `[...][li:related]`                             |
| `markdown-language-tools` | markdown, pandoc     | `<!--- spares: start markdown-language-tools --->` | `[...][li]`, `[...][li:dependent]`, `[...][li:related]`                             |
| `latex-note`              | tex, latex, plaintex | `% spares: start`                                  | `\key{...}`, `\li{...}`, `\li[dependent]{...}`, `\li[related]{...}`                 |
| `typst`                   | typst                | `// spares: start`                                 | `#key[...]`, `#lin[...]`, `#lin(rel: "dependent")[...]`, `#lin(rel: "related")[...]` |

As you type inside one of those blocks, matching keywords are shown in a
popup menu. The matching uses fuzzy subsequence matching, so typing `Le`
will suggest `Levy's Continuity Theorem`.

Markdown links only complete once the `[li]` reference is present (type
`[][li]`, then move the cursor into the first pair of brackets), since a
bare `[` is not a spares note reference.

The keyword list is cached on first use and refreshed in the background
(checks for note mutations every 2 minutes). You can also manually refresh
with `:SparesRefreshKeywords` or trigger completion with
`<Plug>(spares-complete-keyword)` mapped to `<C-x><C-k>` (as shown above).
