local M = {}

function M.setup(opts)
  opts = opts or {}
  if opts.binary then vim.g.spares_binary = opts.binary end
  if opts.notes_dir then vim.g.spares_notes_dir = opts.notes_dir end
end

-- Syntax of each spares parser, keyed by parser name.
-- `marker` is the parser's `spares: start` comment: a file must contain it when
-- opened to opt into keyword completion. `blocks` are the delimiters completion
-- triggers inside; `suffix` (markdown reference links) is a pattern that must
-- follow the closing delimiter for the block to count as a note reference.
local parsers = {
  markdown = {
    ext = 'md',
    filetypes = { 'markdown', 'pandoc' },
    marker = '<!--- spares: start --->',
    blocks = {
      { prefix = '[', open = '[', close = ']', suffix = '^%[li' },
    },
  },
  ['markdown-language-tools'] = {
    ext = 'md',
    filetypes = { 'markdown', 'pandoc' },
    marker = '<!--- spares: start markdown-language-tools --->',
    blocks = {
      { prefix = '[', open = '[', close = ']', suffix = '^%[li' },
    },
  },
  ['latex-note'] = {
    ext = 'tex',
    filetypes = { 'tex', 'latex', 'plaintex' },
    marker = '% spares: start',
    blocks = {
      { prefix = '\\key{', open = '{', close = '}' },
      { prefix = '\\li{', open = '{', close = '}' },
      { pattern = '\\li%b[]{', open = '{', close = '}' },
    },
  },
  typst = {
    ext = 'typ',
    filetypes = { 'typst' },
    marker = '// spares: start',
    blocks = {
      { prefix = '#key[', open = '[', close = ']' },
      { prefix = '#lin[', open = '[', close = ']' },
      { pattern = '#lin%b()%[', open = '[', close = ']' },
    },
  },
}

local parsers_by_filetype = {}
local parsers_by_ext = {}
for name, parser in pairs(parsers) do
  parsers_by_ext[parser.ext] = parsers_by_ext[parser.ext] or {}
  table.insert(parsers_by_ext[parser.ext], name)
  for _, ft in ipairs(parser.filetypes) do
    parsers_by_filetype[ft] = parsers_by_filetype[ft] or {}
    table.insert(parsers_by_filetype[ft], name)
  end
end

local function find_binary()
  local g = vim.g.spares_binary
  if g and type(g) == 'string' and g ~= '' then
    return vim.fn.expand(g)
  end
  if vim.fn.executable('spares') == 1 then
    return 'spares'
  end
  return nil
end

local function find_notes_dir()
  local g = vim.g.spares_notes_dir
  if g and type(g) == 'string' and g ~= '' then
    return vim.fn.expand(g)
  end
  -- The clone of the notes repository in your collection's directory on this machine's host
  local root = vim.env.SPARES_ROOT
  if not root or root == '' then
    root = (vim.env.HOME or vim.fn.expand('~')) .. '/.local/share/spares'
  end
  local users = vim.fn.glob(root .. '/users/*', false, true)
  if #users == 1 then
    return users[1] .. '/notes'
  end
  return root .. '/notes'
end

-- Links in `bufstr` across Typst (`#lin[...]`), Markdown (`[...][li...]`), and LaTeX
-- (`\li[...]{...}`): each entry records `kind`, `s`/`e` (outer bounds), `kw_s`/`kw_e` (keyword),
-- and syntax-specific bounds for editing the relation.
local function links_in(bufstr)
  local links = {}
  -- Typst: #lin[...] and #lin(...)[...]
  local search = 1
  while true do
    local s = bufstr:find('#lin', search, true)
    if not s then break end
    local i = s + 4
    local args_s, args_e
    if bufstr:sub(i, i) == '(' then
      local _, e = bufstr:find('^%b()', i)
      if e and bufstr:sub(e + 1, e + 1) == '[' then
        args_s, args_e = i, e
        i = e + 1
      end
    end
    if bufstr:sub(i, i) == '[' then
      local depth = 1
      local j = i + 1
      while j <= #bufstr and depth > 0 do
        local ch = bufstr:sub(j, j)
        if ch == '[' then
          depth = depth + 1
        elseif ch == ']' then
          depth = depth - 1
        end
        j = j + 1
      end
      if depth > 0 then break end
      table.insert(links, {
        kind = 'typst',
        s = s,
        e = j - 1,
        args_s = args_s,
        args_e = args_e,
        kw_s = i + 1,
        kw_e = j - 2,
      })
      search = j
    else
      search = s + 4
    end
  end

  -- Markdown: [keyword][li...]
  search = 1
  while true do
    local s, e, kw, suffix = bufstr:find('%[([^%[%]]-)%]%[li([^%[%]]-)%]', search)
    if not s then break end
    local kw_s = s + 1
    local kw_e = kw_s + #kw - 1
    local label_s = kw_e + 3 -- right after `][`
    local label_e = e - 1 -- right before `]`
    table.insert(links, {
      kind = 'markdown',
      s = s,
      e = e,
      kw_s = kw_s,
      kw_e = kw_e,
      label_s = label_s,
      label_e = label_e,
      suffix = suffix,
    })
    search = e + 1
  end

  -- LaTeX: \li{keyword} and \li[relation]{keyword}
  search = 1
  while true do
    local s = bufstr:find('\\li', search, true)
    if not s then break end
    local i = s + 3
    local opt_s, opt_e
    if bufstr:sub(i, i) == '[' then
      local _, e = bufstr:find('^%b[]', i)
      if e and bufstr:sub(e + 1, e + 1) == '{' then
        opt_s, opt_e = i, e
        i = e + 1
      end
    end
    if bufstr:sub(i, i) == '{' then
      local _, brace_e = bufstr:find('^%b{}', i)
      if not brace_e then break end
      table.insert(links, {
        kind = 'latex',
        s = s,
        e = brace_e,
        opt_s = opt_s,
        opt_e = opt_e,
        kw_s = i + 1,
        kw_e = brace_e - 1,
      })
      search = brace_e + 1
    else
      search = s + 3
    end
  end

  return links
end

-- The buffer as one string, and the 1-indexed offset of the cursor in it.
local function buffer_and_cursor()
  local cursor = vim.fn.getpos('.')
  local cur_lnum, cur_1col = cursor[2], cursor[3]
  if cur_lnum < 1 then return nil end
  local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  local pos = 0
  for i = 1, cur_lnum - 1 do
    pos = pos + #lines[i] + 1
  end
  return table.concat(lines, '\n'), pos + cur_1col
end

-- The link (`#lin[...]`, `[...][li...]`, or `\li{...}`) the cursor is in.
local function link_under_cursor()
  local bufstr, cur = buffer_and_cursor()
  if not bufstr then return nil end
  for _, link in ipairs(links_in(bufstr)) do
    if cur >= link.s and cur <= link.e then
      return link, bufstr
    end
  end
  return nil
end

local function get_keyword_under_cursor()
  local link, bufstr = link_under_cursor()
  if not link then return nil end
  return bufstr:sub(link.kw_s, link.kw_e)
end

-- Byte offset (1-indexed) in the buffer -> (0-indexed row, 0-indexed col).
local function offset_to_pos(offset)
  local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  local pos = 0
  for i = 1, #lines do
    if offset <= pos + #lines[i] + 1 then
      return i - 1, offset - pos - 1
    end
    pos = pos + #lines[i] + 1
  end
  return #lines - 1, #lines[#lines]
end

local relations = { prerequisite = true, dependent = true, related = true }

-- Sets which way the link under the cursor points (`#lin[...]`, `[...][li...]`, or `\li{...}`):
-- `dependent` (the linked note builds on this one), `related` (neither builds on the other),
-- or `prerequisite`, the default.
function M.set_link_relation(rel)
  if not relations[rel] then
    vim.notify('spares: rel must be prerequisite, dependent or related', vim.log.levels.ERROR)
    return
  end
  local link, bufstr = link_under_cursor()
  if not link then
    vim.notify('spares: no spares link enclosing cursor', vim.log.levels.WARN)
    return
  end
  if link.kind == 'typst' then
    local args = link.args_s and bufstr:sub(link.args_s + 1, link.args_e - 1) or ''
    -- Keep any other arguments, and replace or drop `rel:`
    local others = {}
    for arg in (args .. ','):gmatch('([^,]*),') do
      local trimmed = arg:match('^%s*(.-)%s*$')
      if trimmed ~= '' and not trimmed:match('^rel%s*:') then
        table.insert(others, trimmed)
      end
    end
    if rel ~= 'prerequisite' then
      table.insert(others, 'rel: "' .. rel .. '"')
    end
    local new_args = #others > 0 and ('(' .. table.concat(others, ', ') .. ')') or ''
    local from = link.s + 4
    local to = (link.args_e or (link.s + 3)) + 1
    local sr, sc = offset_to_pos(from)
    local er, ec = offset_to_pos(to)
    vim.api.nvim_buf_set_text(0, sr, sc, er, ec, { new_args })
  elseif link.kind == 'markdown' then
    local digits = (link.suffix or ''):match('^(%d*)') or ''
    local new_label = rel == 'prerequisite' and ('li' .. digits) or ('li' .. digits .. ':' .. rel)
    local sr, sc = offset_to_pos(link.label_s)
    local er, ec = offset_to_pos(link.label_e + 1)
    vim.api.nvim_buf_set_text(0, sr, sc, er, ec, { new_label })
  elseif link.kind == 'latex' then
    local new_opt = rel == 'prerequisite' and '' or ('[' .. rel .. ']')
    local from = link.s + 3
    local to = (link.opt_e or (link.s + 2)) + 1
    local sr, sc = offset_to_pos(from)
    local er, ec = offset_to_pos(to)
    vim.api.nvim_buf_set_text(0, sr, sc, er, ec, { new_opt })
  end
end

local function run(args)
  local binary = find_binary()
  if not binary then return nil end
  local out = vim.fn.system({ binary, unpack(args) })
  if vim.v.shell_error ~= 0 then return nil end
  if not out or out == '' then return nil end
  local trimmed = out:match('^%s*(.-)%s*$')
  if trimmed == '' or trimmed == 'null' then return nil end
  return trimmed
end

-- Note ids are letters (`gir`). The API sends them as their letters read as a
-- base-27 number left-aligned to 8 places (`a` = 1 … `z` = 26, an empty place
-- = 0). Lua numbers are doubles, which hold these 39-bit values exactly.
local NOTE_ID_PLACES = 8
local NOTE_ID_RADIX = 27

-- The letters of a note id from the API, or nil if it is not one.
function M.note_id_letters(id)
  if type(id) ~= 'number' or id ~= math.floor(id) then return nil end
  local places = {}
  local rest = id
  for i = NOTE_ID_PLACES, 1, -1 do
    places[i] = rest % NOTE_ID_RADIX
    rest = math.floor(rest / NOTE_ID_RADIX)
  end
  if rest ~= 0 or places[1] == 0 then return nil end
  local letters = {}
  local ended = false
  for i = 1, NOTE_ID_PLACES do
    if places[i] == 0 then
      ended = true
    elseif ended then
      return nil
    else
      letters[#letters + 1] = string.char(96 + places[i])
    end
  end
  return table.concat(letters)
end

-- The number the API uses for a note id written as 1 to 8 letters, or nil.
function M.note_id_number(letters)
  local s = letters:lower()
  if not s:match('^%l+$') or #s > NOTE_ID_PLACES then return nil end
  local id = 0
  for i = 1, NOTE_ID_PLACES do
    id = id * NOTE_ID_RADIX + (i <= #s and (s:byte(i) - 96) or 0)
  end
  return id
end

local function resolve_path(note_id)
  local letters = type(note_id) == 'string' and note_id or M.note_id_letters(note_id)
  if not letters then return nil end
  local raw = run({ 'note', 'get', letters, '--output-format', 'json' })
  if not raw then return nil end
  local ok, note = pcall(vim.fn.json_decode, raw)
  if not ok or type(note) ~= 'table' then return nil end

  if type(note.raw_path) == 'string' and note.raw_path ~= '' then
    return note.raw_path
  end

  local pname = note.parser_name
  local base_name = nil
  if (not pname and note.parser_id) or (pname and not parsers[pname]) then
    local raw2 = run({ 'parser', 'list' })
    if raw2 then
      local ok2, parser_rows = pcall(vim.fn.json_decode, raw2)
      if ok2 and type(parser_rows) == 'table' then
        for _, p in ipairs(parser_rows) do
          if type(p) == 'table' and ((note.parser_id and p.id == note.parser_id) or (pname and p.name == pname)) then
            pname = pname or p.name
            if type(p.config) == 'table' and type(p.config.base) == 'string' then
              base_name = p.config.base
            end
            break
          end
        end
      end
    end
  end
  if not pname then return nil end

  local spec = parsers[pname] or (base_name and parsers[base_name])
  local ext = spec and spec.ext or pname
  local notes_dir = find_notes_dir():gsub('/+$', '')
  return string.format('%s/%s/%s.%s', notes_dir, pname, letters, ext)
end

local function find_line(path, keyword)
  local out = vim.fn.system({ 'rg', '-F', '-n', '--', keyword, path })
  if vim.v.shell_error == 0 and out and out ~= '' then
    return tonumber(out:match('^(%d+):'))
  end
  return nil
end

function M.open()
  local binary = find_binary()
  if not binary then
    vim.notify(
      'spares: binary not found — set vim.g.spares_binary or add spares to PATH',
      vim.log.levels.ERROR
    )
    return
  end

  local kw = get_keyword_under_cursor()
  if not kw then
    vim.notify('spares: no spares link enclosing cursor', vim.log.levels.WARN)
    return
  end
  kw = kw:match('^%s*(.-)%s*$')
  if not kw or kw == '' then
    vim.notify('spares: empty keyword in link', vim.log.levels.WARN)
    return
  end

  local raw = run({ 'keyword', 'search', kw, '--output-format', 'json' })
  if not raw then
    vim.notify('spares: no match for "' .. kw .. '"', vim.log.levels.WARN)
    return
  end

  local ok, res = pcall(vim.fn.json_decode, raw)
  if not ok or type(res) ~= 'table' or not res.matched_keyword or not res.note_id then
    vim.notify(
      'spares: unexpected search result for "' .. kw .. '"',
      vim.log.levels.ERROR
    )
    return
  end

  local path = resolve_path(res.note_id)
  if not path then
    local id_label = type(res.note_id) == 'string'
      and res.note_id
      or (M.note_id_letters(res.note_id) or tostring(res.note_id))
    vim.notify(
      'spares: could not resolve file path for note ' .. id_label,
      vim.log.levels.ERROR
    )
    return
  end
  if vim.fn.filereadable(path) == 0 then
    vim.notify('spares: note file not found: ' .. path, vim.log.levels.ERROR)
    return
  end

  local lineno = find_line(path, res.matched_keyword)
  vim.cmd('edit ' .. vim.fn.fnameescape(path))
  if lineno then
    vim.api.nvim_win_set_cursor(0, { lineno, 0 })
    vim.cmd('normal! zz')
  end
end

function M.complete_tags()
  local binary = find_binary()
  if not binary then
    vim.notify(
      'spares: binary not found — set vim.g.spares_binary or add spares to PATH',
      vim.log.levels.ERROR
    )
    return
  end

  -- Tag names are kebab/colon separated (e.g. `physics:e-and-m`), so the
  -- partial word cannot stop at `%w`: doing so would leave the already-typed
  -- text in place and the completion would be appended to it.
  local current_line = vim.api.nvim_get_current_line()
  local cursor_col = vim.api.nvim_win_get_cursor(0)[2]
  local current_word = current_line:sub(1, cursor_col):match('[%w%-_:%.]+$') or ''
  -- 1-indexed column of the first character of the partial; `vim.fn.complete`
  -- replaces from here to the cursor.
  local start_col = cursor_col - #current_word + 1

  local job = vim.fn.jobstart({ binary, 'tag', 'list', '--short', '--limit', '10000' }, {
    stdout_buffered = true,
    on_stdout = function(_, data)
      if data then
        local tags = {}
        for _, tag in ipairs(data) do
          if tag ~= '' and tag:find(current_word, 1, true) then
            table.insert(tags, tag)
          end
        end
        if vim.api.nvim_get_mode().mode ~= 'i' then return end
        vim.fn.complete(start_col, tags)
      end
    end,
    on_stderr = function(_, data)
      local msg = data and table.concat(data, '\n'):match('^%s*(.-)%s*$') or ''
      if msg ~= '' then
        vim.notify('Error running spares: ' .. msg, vim.log.levels.ERROR)
      end
    end,
  })
  if job <= 0 then
    vim.notify('Failed to start spares job', vim.log.levels.ERROR)
  end
end

-- Keyword completion ---------------------------------------------------------

M._keywords = nil
M._keywords_loading = false
M._last_event_id = nil
M._event_job = nil
-- Set when a completion request arrives before the keyword cache has loaded.
-- The cache loads asynchronously, so without this the characters typed during
-- that first load produce no popup at all.
M._pending_complete = false

-- Replay a completion request that was dropped while the cache was loading.
local function replay_pending_complete()
  if not M._pending_complete then return end
  M._pending_complete = false
  vim.schedule(function()
    if vim.api.nvim_get_mode().mode ~= 'i' then return end
    M.complete_keywords({ auto = true })
  end)
end

function M.refresh_keywords()
  local binary = find_binary()
  if not binary then
    vim.notify(
      'spares: binary not found — set vim.g.spares_binary or add spares to PATH',
      vim.log.levels.ERROR
    )
    return
  end

  if M._keywords_loading then return end
  M._keywords_loading = true

  local job = vim.fn.jobstart({ binary, 'keyword', 'list', '--short' }, {
    stdout_buffered = true,
    on_stdout = function(_, data)
      if data then
        local keywords = {}
        for _, kw in ipairs(data) do
          if kw ~= '' then
            table.insert(keywords, kw)
          end
        end
        M._keywords = keywords
      end
    end,
    on_stderr = function(_, data)
      local msg = data and table.concat(data, '\n') or ''
      if msg ~= '' then
        vim.notify('Error loading spares keywords: ' .. msg, vim.log.levels.ERROR)
      end
    end,
    on_exit = function()
      M._keywords_loading = false
      if M._keywords then
        replay_pending_complete()
      else
        M._pending_complete = false
      end
    end,
  })
  if job <= 0 then
    M._keywords_loading = false
    M._pending_complete = false
    vim.notify('Failed to start spares job for keywords', vim.log.levels.ERROR)
  end
end

-- Returns (start_col, partial) when the cursor is inside a keyword block of the
-- given parser on the current line. start_col is the 1-indexed column of the
-- first character after the opening delimiter. partial is the text typed so far.
-- Only scans the current line (single-line blocks), so multi-line references
-- get completion only on the first line. The manual <Plug> is the fallback.
local function get_keyword_block(parser)
  local line = vim.api.nvim_get_current_line()
  local cur_0col = vim.api.nvim_win_get_cursor(0)[2]
  if cur_0col < 1 then return nil end

  local best_start = nil
  for _, block in ipairs(parser.blocks) do
    local i = 1
    while true do
      local s, e
      if block.pattern then
        s, e = line:find(block.pattern, i)
      else
        s, e = line:find(block.prefix, i, true)
      end
      if not s then break end

      local content_start = e + 1

      local depth = 1
      local j = content_start
      while j <= #line and depth > 0 do
        local ch = line:sub(j, j)
        if ch == block.open then
          depth = depth + 1
        elseif ch == block.close then
          depth = depth - 1
        end
        j = j + 1
      end

      local inside
      if depth > 0 then
        -- Unclosed on this line; the cursor is inside if past the delimiter.
        -- A block needing a suffix cannot be recognized until it is closed.
        inside = not block.suffix and cur_0col + 1 >= content_start
      else
        local close_1 = j - 1
        inside = (cur_0col + 1) >= content_start
          and (cur_0col + 1) <= close_1
          and (not block.suffix or line:sub(close_1 + 1):find(block.suffix) ~= nil)
      end

      -- Keep the innermost match, whichever block type it came from.
      if inside and (not best_start or content_start > best_start) then
        best_start = content_start
      end

      i = s + 1
    end
  end

  if not best_start then return nil end

  local partial = line:sub(best_start, cur_0col)
  return best_start, partial
end

-- Keyword completion is opt-in per file: the buffer must have contained its
-- parser's `spares: start` comment when it was opened.
local function buffer_parser()
  -- Detect on demand. When the plugin is lazy-loaded by its own keymap, the
  -- BufReadPost/FileType autocmds are registered only once the key is pressed,
  -- which is too late to have seen the buffer that triggered the load.
  if not vim.b.spares_detected then M.detect_buffer() end
  local name = vim.b.spares_parser
  return name and parsers[name] or nil
end

local function candidate_parsers_for_buf(bufnr)
  local candidates = parsers_by_filetype[vim.bo[bufnr].filetype]
  if candidates and #candidates > 0 then return candidates end
  local ext = vim.fn.fnamemodify(vim.api.nvim_buf_get_name(bufnr), ':e')
  return parsers_by_ext[ext]
end

function M.detect_buffer(bufnr)
  bufnr = bufnr or vim.api.nvim_get_current_buf()
  if not vim.api.nvim_buf_is_loaded(bufnr) then return end

  local candidates = candidate_parsers_for_buf(bufnr)
  local matched_name = nil
  if candidates then
    local lines = vim.api.nvim_buf_get_lines(bufnr, 0, -1, false)
    for _, line in ipairs(lines) do
      for _, name in ipairs(candidates) do
        if line:find(parsers[name].marker, 1, true) then
          matched_name = name
          break
        end
      end
      if matched_name then break end
    end
  end

  vim.b[bufnr].spares_parser = matched_name
  vim.b[bufnr].spares_detected = true

  -- Warm the cache as soon as a participating file is opened, so the first
  -- keyword block typed in it completes immediately.
  if matched_name and not M._keywords then
    M.check_event_id()
  end
end

function M.has_enabled_buffer()
  for _, buf in ipairs(vim.api.nvim_list_bufs()) do
    if vim.api.nvim_buf_is_loaded(buf) and vim.b[buf].spares_parser then
      return true
    end
  end
  return false
end

function M.check_event_id()
  local binary = find_binary()
  if not binary then return end
  if M._event_job then return end

  M._event_job = vim.fn.jobstart({ binary, 'event', 'latest' }, {
    stdout_buffered = true,
    on_stdout = function(_, data)
      if not data then return end
      local combined = table.concat(data, ''):match('^%s*(%d+)%s*$')
      if not combined then return end
      local latest = tonumber(combined)
      if not latest then return end
      -- Also refresh when the cache is empty: an earlier load may have failed
      -- after the event id was already recorded, which would otherwise wedge
      -- completion off until the next note mutation.
      if latest ~= M._last_event_id or not M._keywords then
        M._last_event_id = latest
        M.refresh_keywords()
      end
    end,
    on_exit = function()
      M._event_job = nil
      if not M._keywords_loading and not M._keywords then
        M._pending_complete = false
      end
    end,
  })
  if M._event_job <= 0 then
    M._event_job = nil
    M._pending_complete = false
  end
end

function M.complete_keywords(opts)
  local parser = buffer_parser()
  if not parser then
    if not (opts and opts.auto) then
      vim.notify(
        'spares: keyword completion is off for this buffer — add the parser\'s '
          .. '"spares: start" comment and reopen the file',
        vim.log.levels.WARN
      )
    end
    return
  end

  if not M._keywords then
    M._pending_complete = true
    M.check_event_id()
    return
  end

  if vim.api.nvim_get_mode().mode ~= 'i' then return end

  local start_col, partial = get_keyword_block(parser)
  if not start_col or not partial or partial == '' then return end

  local matches = vim.fn.matchfuzzy(M._keywords, partial)
  if #matches > 50 then
    matches = { unpack(matches, 1, 50) }
  end
  if #matches > 0 then
    vim.fn.complete(start_col, matches)
  end
end

return M
