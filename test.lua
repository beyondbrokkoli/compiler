#!/usr/bin/env lua
-- test.lua — the minimal proof engine.
--
-- Three standards arbitrate every case:
--   1. the dialect's own laws   (.want pins + the law catalog)
--   2. lua5.4
--   3. luajit
-- The two Luas arbitrate each other; alm is judged against their
-- agreement; a runtime pair that cannot arbitrate yields its own
-- verdict, never a pass. A split is green only when the law catalog
-- (below) names the law that explains it — an unnamed split is a finding.
--
-- Cases live in cases/ as plain .lua files. Expectations live beside
-- them as <name>.want, frozen from observation (`--freeze`), never
-- written first. A case without a .want is a probe: the rig observes
-- and reports, and the gate stays green while you explore.
--
-- Two things the gate will not grade, both Card 1. An ice — the
-- compiler aborting (exit >= 128, or a stderr carrying Rust's
-- "panicked at") — is its own verdict, red on every lane and on probes
-- too: an aborting case cannot be green, and --freeze dies on it
-- instead of pinning the crash. A refusal pattern may not be empty:
-- it would match anything. And the tree is guarded against the binary
-- it runs: with no ALM_BIN set, a source of the binary (src/,
-- crates/alm-abi, crates/alm-driver, the manifests) newer than the
-- binary, or a file under crates/alm-rt newer than
-- target/release/libalm_rt.a, is a config error naming
-- cargo build --release --workspace.
--
-- The matrix: every case runs on every surface — 32 toggle
-- combinations (the five independent flags) plus the two compat
-- presets = 34 lanes. A .want may trim: `matrix: minimal` = default +
-- single flips + presets; `matrix: off` = the default lane alone.
--
-- .want grammar (one directive per line, # comments, unknown = error):
--   alm: accept | refuse /lua-pattern/
--   exe: agree | out /pat/ | fatal /pat/
--   lua54: runs | out /pat/ | fails /pat/
--   luajit: runs | out /pat/ | fails /pat/
--   pair: agree | split
--   split: <divergence id from the catalog>
--   stable: refuse | agree      (matrix law: holds on every lane)
--   matrix: full | minimal | off
-- alm/exe/split are judged on the default lane; stable on all lanes.
--
-- Usage:
--   lua test.lua                 gate: every case, its full matrix
--   lua test.lua <substr>        only cases whose name contains substr
--   lua test.lua --lanes=check   compile lane only (no builds, no runs)
--   lua test.lua --freeze NAME   observe NAME, write cases/NAME.want
--   lua test.lua --list          list cases and their matrix settings
--
-- Exit codes: 0 green · 1 red · 2 config error.

local function die(msg)
  io.stderr:write("test.lua: " .. msg .. "\n")
  os.exit(2)
end

local script_dir = arg[0]:match("^(.*)[/\\][^/\\]+$") or "."
local function shq(s) return "'" .. s:gsub("'", "'\\''") .. "'" end

local ROOT
do
  local f = io.popen("cd " .. shq(script_dir) .. " 2>/dev/null && pwd")
  ROOT = f and f:read("*l")
  if f then f:close() end
  if not ROOT or ROOT == "" then die("cannot resolve the repo root from " .. script_dir) end
end

local ALM = os.getenv("ALM_BIN")
if not ALM then
  for _, p in ipairs({ "target/release/alm", "target/debug/alm" }) do
    local f = io.open(ROOT .. "/" .. p, "r")
    if f then f:close() ALM = ROOT .. "/" .. p break end
  end
end
if not ALM then die("no alm binary — run cargo build --release --workspace, or set ALM_BIN") end

local LUA54 = os.getenv("LUA54") or "lua5.4"
local LUAJIT = os.getenv("LUAJIT") or "luajit"
local TMO = tonumber(os.getenv("RIG_TIMEOUT") or 10)
local CASES = ROOT .. "/cases"
local SCRATCH = ROOT .. "/target/rig"
os.execute("mkdir -p " .. shq(SCRATCH))
io.stdout:setvbuf("line")

-- ---------------------------------------------------------------- exec

local seq = 0
local function exec(dir, cmd)
  seq = seq + 1
  local out, errf = SCRATCH .. "/out." .. seq, SCRATCH .. "/err." .. seq
  local ok, kind, code = os.execute(string.format(
    "cd %s && timeout -k 1 %d %s >%s 2>%s", shq(dir), TMO, cmd, shq(out), shq(errf)))
  local code_n
  if ok == true then code_n = 0
  elseif type(ok) == "number" then code_n = ok
  elseif kind == "exit" then code_n = code or 1
  else code_n = 128 + (code or 1) end
  local rf, ef = io.open(out, "r"), io.open(errf, "r")
  local o = rf and rf:read("*a") or ""
  local e = ef and ef:read("*a") or ""
  if rf then rf:close() end
  if ef then ef:close() end
  os.remove(out)
  os.remove(errf)
  return { code = code_n, out = o, err = e }
end

local function first_line(s) return (s:match("^(.-)\n") or s):gsub("%s+$", "") end

local function installed(bin)
  local ok = os.execute("command -v " .. shq(bin) .. " >/dev/null 2>&1")
  return ok == true or (type(ok) == "number" and ok == 0) or false
end

-- ---------------------------------------------------------------- lanes

-- The five independent toggle families; the first value is the default.
local FAMILIES = {
  { flag = "--index-base", vals = { "0", "1" } },
  { flag = "--for-limit",  vals = { "exclusive", "inclusive" } },
  { flag = "--len",        vals = { "reserve", "run" } },
  { flag = "--floor-div",  vals = { "allow", "refuse" } },
  { flag = "--div",        vals = { "const", "runtime" } },
}

local function bit(i, k) return math.floor(i / 2 ^ (k - 1)) % 2 end

-- The default lane is always combos[1]; the compat presets ride last
-- (an explicit toggle conflict-errors against a preset, so a preset is
-- its own lane, never mixed into the 32).
local function combos(mode)
  local out = { { label = "default", flags = {} } }
  if mode == "off" then return out end
  if mode == "minimal" then
    for _, fam in ipairs(FAMILIES) do
      out[#out + 1] = {
        label = fam.flag:sub(3) .. "=" .. fam.vals[2],
        flags = { fam.flag .. "=" .. fam.vals[2] },
      }
    end
  else
    local n = #FAMILIES
    for i = 1, 2 ^ n - 1 do
      local flags, names = {}, {}
      for k = 1, n do
        if bit(i, k) == 1 then
          flags[#flags + 1] = FAMILIES[k].flag .. "=" .. FAMILIES[k].vals[2]
          names[#names + 1] = FAMILIES[k].flag:sub(3) .. "=" .. FAMILIES[k].vals[2]
        end
      end
      out[#out + 1] = { label = table.concat(names, "+"), flags = flags }
    end
  end
  out[#out + 1] = {
    label = "compat:lua5.4", flags = { "--compat=lua5.4" },
    implied = { "--index-base=1", "--for-limit=inclusive", "--len=run",
      "--floor-div=allow", "--div=runtime" },
  }
  out[#out + 1] = {
    label = "compat:luajit", flags = { "--compat=luajit" },
    implied = { "--index-base=1", "--for-limit=inclusive", "--len=run",
      "--floor-div=refuse", "--div=runtime" },
  }
  return out
end

-- the surface a lane actually runs under: its flags plus, for a
-- preset lane, the flags the preset implies (the catalog matches on
-- this, not on the bare CLI args)
local function lane_surface(combo)
  local all = {}
  for _, f in ipairs(combo.flags) do all[#all + 1] = f end
  for _, f in ipairs(combo.implied or {}) do all[#all + 1] = f end
  return all
end

local function alm_cmd(flags)
  local cmd = shq(ALM)
  for _, f in ipairs(flags) do cmd = cmd .. " " .. f end
  return cmd
end

local function alm_check(src, flags)
  local r = exec(ROOT, alm_cmd(flags) .. " " .. shq(src))
  if r.code == 0 then return { kind = "accept" } end
  -- an abort is not a refusal (Card 1a): a signal death, or any stderr
  -- carrying Rust's panic header, is its own verdict — a crashed
  -- compiler satisfies no refuse pin
  if r.code >= 128 or r.err:find("panicked at", 1, true) then
    return { kind = "ice", err = r.err, code = r.code }
  end
  return { kind = "refuse", err = r.err }
end

local function alm_run(src, flags, dir)
  os.execute("mkdir -p " .. shq(dir))
  local rb = exec(dir, alm_cmd(flags) .. " -o a --exe " .. shq(src))
  if rb.code ~= 0 then return { kind = "bfail", err = rb.err } end
  local rr = exec(dir, shq("./a"))
  -- the runtime fatal aborts (SIGABRT): the message decides, the code confirms
  if rr.err:find("alm fatal:", 1, true) then
    return { kind = "fatal", out = rr.out, err = rr.err }
  end
  if rr.err:find("alm leak error", 1, true) then
    return { kind = "leak", out = rr.out, err = rr.err }
  end
  if rr.code == 124 then return { kind = "timeout", out = rr.out, err = rr.err } end
  if rr.code >= 128 then
    return { kind = "crash", out = rr.out, err = rr.err }
  end
  return { kind = "ran", out = rr.out, err = rr.err }
end

local function interp(bin, src)
  local r = exec(CASES, shq(bin) .. " " .. shq(src))
  if r.code == 124 then return { kind = "timeout", out = r.out, err = r.err } end
  if r.code >= 128 then return { kind = "crash", out = r.out, err = r.err } end
  if r.code ~= 0 then return { kind = "fails", out = r.out, err = r.err } end
  return { kind = "ran", out = r.out }
end

-- ---------------------------------------------------------------- catalog
-- The lawful splits. An exe-vs-Lua disagreement is green only when an
-- entry here names its law — an unnamed split is a finding, red until
-- the lead rules. `closes` names the surface setting whose presence in
-- a lane closes the divergence (the split applies to lanes lacking it);
-- an entry without `closes` applies everywhere. The specific law wins
-- over the general one for display, but a .want may pin any applicable
-- id — naming a split is the lead's call, never the rig's.

local CATALOG = {
  { id = "base0-rows",
    law = "rows index from 0; real Lua indexes tables from 1",
    closes = "--index-base=1" },
  { id = "zero-render-absent",
    law = "a read proven absent renders 0, never nil" },
  { id = "for-limit-exclusive",
    law = "the numeric for-limit excludes the limit; Lua runs it inclusive",
    closes = "--for-limit=inclusive" },
}

for _, e in ipairs(CATALOG) do
  if type(e.id) ~= "string" or type(e.law) ~= "string"
      or (e.closes ~= nil and (type(e.closes) ~= "string"
        or not e.closes:match("^%-%-%S+="))) then
    die("catalog entry '" .. tostring(e.id) .. "' is malformed")
  end
end

-- Every entry whose closing setting is absent from the lane's surface
-- applies to it; unconditional entries apply everywhere. The specific
-- law wins over the general one for display, but a .want may pin any
-- applicable id — naming the split is the lead's call.
local function catalog_ids(entries, combo)
  local surface = lane_surface(combo)
  local ids, conditional = {}, {}
  for _, e in ipairs(entries) do
    local applies
    if not e.closes then
      applies = true
    else
      local has = false
      for _, f in ipairs(surface) do
        if f == e.closes then has = true break end
      end
      applies = not has
    end
    if applies then
      if e.closes then conditional[#conditional + 1] = e.id
      else ids[#ids + 1] = e.id end
    end
  end
  for _, id in ipairs(conditional) do ids[#ids + 1] = id end
  return ids
end

-- ---------------------------------------------------------------- want

local PAT_MAGIC = "[%%%(%)%[%]%.%+%-%*%?%^%$]"
local function pat(s) return (s:gsub(PAT_MAGIC, "%%%0")) end

-- an interpreter's failure line is `<bin>: <path>:<line>: <the message>`;
-- the pin carries the message, never the path or the line number
local function fail_core(err)
  local line = first_line(err)
  return line:match("^%S+:%s*.-:%d+:%s*(.*)$") or line
end

local function load_want(name)
  local f = io.open(CASES .. "/" .. name .. ".want", "r")
  if not f then return nil end
  local w = { matrix = "full" }
  local ln = 0
  for line in f:lines() do
    ln = ln + 1
    local line = line:gsub("%s+$", "")
    if line ~= "" and not line:match("^#") then
      local key, rest = line:match("^(%S+)%:%s*(.+)$")
      local function bad() die(name .. ".want line " .. ln .. ": unknown directive: " .. line) end
      if not key then bad() end
      if key == "matrix" then
        if rest ~= "full" and rest ~= "minimal" and rest ~= "off" then bad() end
        w.matrix = rest
      elseif key == "alm" then
        if rest == "accept" then w.alm = "accept"
        else
          local p = rest:match("^refuse%s+/(.*)/$")
          if not p then bad() end
          if p == "" then die(name .. ".want line " .. ln
            .. ": empty refusal pattern — it would match anything") end
          w.alm, w.alm_pat = "refuse", p
        end
      elseif key == "exe" then
        if rest == "agree" then w.exe = "agree"
        else
          local kind, p = rest:match("^(%a+)%s+/(.*)/$")
          if not kind or (kind ~= "out" and kind ~= "fatal") then bad() end
          w.exe, w.exe_pat = kind, p
        end
      elseif key == "lua54" or key == "luajit" then
        local slot = key == "lua54" and "l54" or "ljit"
        if rest == "runs" then w[slot] = "runs"
        else
          local kind, p = rest:match("^(%a+)%s+/(.*)/$")
          if not kind or (kind ~= "out" and kind ~= "fails") then bad() end
          w[slot], w[slot .. "_pat"] = kind, p
        end
      elseif key == "pair" then
        if rest ~= "agree" and rest ~= "split" then bad() end
        w.pair = rest
      elseif key == "split" then
        w.split_id = rest
      elseif key == "stable" then
        if rest ~= "refuse" and rest ~= "agree" then bad() end
        w.stable = rest
      else
        bad()
      end
    end
  end
  f:close()
  return w
end

-- ---------------------------------------------------------------- observe

local function verdict_of(check, run, pair, entries, combo, check_only, prefer)
  if check.kind == "ice" then return "ice" end
  if check.kind == "refuse" then return "refuse" end
  if check_only then return "accept?" end
  if run.kind ~= "ran" then return run.kind end
  if pair.kind == "consensus" then
    if run.out == pair.out then return "agree" end
    local ids = catalog_ids(entries, combo)
    if #ids == 0 then return "split:?" end
    local display = ids[1]
    if prefer then
      for _, id in ipairs(ids) do
        if prefer[id] then display = id break end
      end
    end
    return "split:" .. display
  end
  return pair.kind
end

local function observe(name, src, matrix_mode, check_only, entries, prefer)
  os.execute("rm -rf " .. shq(SCRATCH .. "/" .. name))
  local lanes = combos(matrix_mode)
  local l54 = HAVE54 and interp(LUA54, src) or nil
  local ljit = HAVEJIT and interp(LUAJIT, src) or nil
  local pair
  if l54 and ljit and l54.kind == "ran" and ljit.kind == "ran" then
    pair = (l54.out == ljit.out) and { kind = "consensus", out = l54.out }
      or { kind = "pair-split" }
  else
    pair = { kind = "pair-none" }
  end
  local details = {}
  for ci, combo in ipairs(lanes) do
    local check = alm_check(src, combo.flags)
    local run
    if check.kind == "accept" and not check_only then
      run = alm_run(src, combo.flags, SCRATCH .. "/" .. name .. "/" .. ci)
    end
    details[ci] = {
      combo = combo, check = check, run = run,
      v = verdict_of(check, run, pair, entries, combo, check_only, prefer),
    }
  end
  return { l54 = l54, ljit = ljit, pair = pair, details = details }
end

-- ---------------------------------------------------------------- judge

local function judge_lua_slot(want, slot, res, label, add)
  local kind, patv = want[slot], want[slot .. "_pat"]
  if not kind then return end
  if not res then
    add(label .. " is not installed — the pin cannot be verified")
    return
  end
  if kind == "runs" and res.kind ~= "ran" then
    add(label .. ": runs — but it failed:\n" .. res.err)
  elseif kind == "out" then
    if res.kind ~= "ran" then
      add(label .. ": out /" .. patv .. "/ — but it failed:\n" .. res.err)
    elseif not res.out:find(patv, 1, false) then
      add(label .. ": out /" .. patv .. "/ — stdout was:\n" .. res.out)
    end
  elseif kind == "fails" then
    if res.kind == "ran" then
      add(label .. ": fails /" .. patv .. "/ — but it ran clean, stdout:\n" .. res.out)
    elseif not (res.err or ""):find(patv, 1, false) then
      add(label .. ": fails /" .. patv .. "/ — stderr was:\n" .. (res.err or ""))
    end
  end
end

local function judge(want, obs, check_only, add, note)
  local d = obs.details[1]

  -- an ICE is its own verdict, red wherever it appears (Card 1a): the
  -- pin checks below grade expectations, and a crashed compiler
  -- satisfies none of them meaningfully — the ice report is the story
  local iced
  for _, dt in ipairs(obs.details) do
    if dt.check.kind == "ice" then
      iced = true
      add("ICE on lane [" .. dt.combo.label .. "] (exit " .. (dt.check.code or "?")
        .. "):\n" .. dt.check.err)
    end
  end
  if iced then return end

  if want.alm == "accept" and d.check.kind ~= "accept" then
    add("alm: accept — the compile refused:\n" .. d.check.err)
  elseif want.alm == "refuse" then
    if d.check.kind ~= "refuse" then
      add("alm: refuse /" .. want.alm_pat .. "/ — the compile accepted")
    elseif not d.check.err:find(want.alm_pat, 1, false) then
      add("alm: refuse /" .. want.alm_pat .. "/ — message mismatch:\n" .. d.check.err)
    end
  end

  if want.stable == "refuse" then
    for _, dt in ipairs(obs.details) do
      if dt.check.kind ~= "refuse" then
        add("stable: refuse — lane [" .. dt.combo.label .. "] accepts")
      elseif want.alm_pat and not dt.check.err:find(want.alm_pat, 1, false) then
        add("stable: refuse — lane [" .. dt.combo.label .. "] message mismatch:\n" .. dt.check.err)
      end
    end
  end

  if check_only then
    if want.exe or want.pair or want.split_id or want.stable == "agree" then
      note("check-only: exe/pair/split/agree pins were not verified this run")
    end
    return
  end

  if want.exe then
    if want.exe == "agree" then
      if obs.pair.kind ~= "consensus" then
        add("exe: agree — the Luas cannot arbitrate (" .. obs.pair.kind .. ")")
      elseif not d.run or d.run.kind ~= "ran" then
        add("exe: agree — the exe did not run clean (" .. tostring(d.run and d.run.kind) .. ")")
      elseif d.run.out ~= obs.pair.out then
        add("exe: agree — the exe diverged:\n-- exe --\n" .. d.run.out
          .. "-- lua --\n" .. obs.pair.out)
      end
    else
      local okkind = (want.exe == "fatal" and d.run and d.run.kind == "fatal")
        or (want.exe == "out" and d.run and d.run.kind == "ran"
          and d.run.out:find(want.exe_pat, 1, false))
      if not okkind then
        add("exe: " .. want.exe .. " /" .. (want.exe_pat or "") .. "/ — observed: "
          .. tostring(d.run and d.run.kind) .. "\n"
          .. (d.run and (d.run.err ~= "" and d.run.err or d.run.out) or "(no run)"))
      end
    end
  end

  judge_lua_slot(want, "l54", obs.l54, "lua54", add)
  judge_lua_slot(want, "ljit", obs.ljit, "luajit", add)

  if want.pair then
    local have = obs.pair.kind == "consensus" and "agree"
      or obs.pair.kind == "pair-split" and "split" or nil
    if have ~= want.pair then
      add("pair: " .. want.pair .. " — observed " .. (have or obs.pair.kind))
    end
  end

  if want.split_id then
    if want.split_id == "?" then
      add("split: ? — name the law in test.lua's catalog, then pin its id here")
    else
      local ids = catalog_ids(CATALOG, { flags = {} })
      local applies = false
      for _, id in ipairs(ids) do
        if id == want.split_id then applies = true break end
      end
      if not d.v:match("^split:") then
        add("split: " .. want.split_id .. " — observed default-lane verdict: " .. d.v)
      elseif not applies then
        add("split: " .. want.split_id
          .. " — that law does not apply to the default surface (its closing setting is present)")
      end
    end
  end

  if want.stable == "agree" then
    for _, dt in ipairs(obs.details) do
      if dt.v ~= "agree" then
        add("stable: agree — lane [" .. dt.combo.label .. "] is " .. dt.v)
      end
    end
  end

  for _, dt in ipairs(obs.details) do
    local where = "lane [" .. dt.combo.label .. "]"
    if dt.v == "split:?" then
      add("unnamed split on " .. where .. "\n-- exe --\n" .. ((dt.run and dt.run.out) or "")
        .. "-- lua --\n" .. (obs.pair.out or "(the Luas could not arbitrate)"))
    elseif dt.v == "fatal" and want.exe ~= "fatal" then
      add("unexpected fatal on " .. where .. ":\n" .. ((dt.run and dt.run.err) or ""))
    elseif dt.v == "leak" then
      add("leak on " .. where .. ":\n" .. ((dt.run and dt.run.err) or ""))
    elseif dt.v == "bfail" or dt.v == "timeout" or dt.v == "crash" then
      add(dt.v .. " on " .. where .. ":\n"
        .. (dt.run and (dt.run.err ~= "" and dt.run.err or dt.run.out) or ""))
    end
  end
end

-- ---------------------------------------------------------------- freeze

local function diag_core(err)
  local line = first_line(err)
  return line:match("Error:%s*(.*)$") or line
end

local function lua_pins(obs, w)
  local slots = { { "lua54", obs.l54 }, { "luajit", obs.ljit } }
  for _, s in ipairs(slots) do
    if s[2] then
      if s[2].kind == "ran" then
        w[#w + 1] = s[1] .. ": out /" .. pat(first_line(s[2].out)) .. "/"
      else
        w[#w + 1] = s[1] .. ": fails /" .. pat(fail_core(s[2].err or "")) .. "/"
      end
    end
  end
end

local function freeze_text(src, entries)
  local obs = observe("__freeze", src, "off", false, entries)
  local d = obs.details[1]
  local w = {}

  -- --freeze pins observations, never a crash (Card 1a): an aborting
  -- compile cannot be frozen, and a refusal whose stderr carries no
  -- message would mint an empty pattern, which matches anything
  if d.check.kind == "ice" then
    die("freeze: the compiler ICEd (exit " .. (d.check.code or "?")
      .. ") — an aborting case cannot be frozen:\n" .. d.check.err)
  end
  if d.check.kind == "refuse" then
    local msg = diag_core(d.check.err)
    if msg == "" then
      die("freeze: the refusal carries no message — an empty refusal pattern would match anything")
    end
    w[#w + 1] = "alm: refuse /" .. pat(msg) .. "/"
  else
    w[#w + 1] = "alm: accept"
    local run = alm_run(src, {}, SCRATCH .. "/__freeze")
    if run.kind == "fatal" then
      w[#w + 1] = "exe: fatal /" .. pat(first_line(run.err)) .. "/"
    elseif run.kind == "ran" then
      if obs.pair.kind == "consensus" then
        if run.out == obs.pair.out then
          w[#w + 1] = "exe: agree"
        else
          -- the law that explains a split is the lead's call: name it
          -- in test.lua's catalog, then pin its id here by hand
          w[#w + 1] = "split: ?"
        end
        w[#w + 1] = "pair: agree"
      elseif obs.pair.kind == "pair-split" then
        w[#w + 1] = "pair: split"
        w[#w + 1] = "exe: out /" .. pat(first_line(run.out)) .. "/"
      else
        w[#w + 1] = "exe: out /" .. pat(first_line(run.out)) .. "/"
      end
    else
      die("freeze: the default lane did not run (" .. run.kind .. "):\n"
        .. (run.err ~= "" and run.err or run.out))
    end
    lua_pins(obs, w)
  end

  os.execute("rm -rf " .. shq(SCRATCH .. "/__freeze"))
  return table.concat(w, "\n") .. "\n"
end

-- ---------------------------------------------------------------- report

local function tally_line(details)
  local order, counts = {}, {}
  for _, dt in ipairs(details) do
    if counts[dt.v] then counts[dt.v] = counts[dt.v] + 1
    else counts[dt.v] = 1 order[#order + 1] = dt.v end
  end
  local parts = {}
  for _, v in ipairs(order) do parts[#parts + 1] = v .. " " .. counts[v] end
  return table.concat(parts, " · ")
end

-- ---------------------------------------------------------------- main

local filter, check_only, freeze_name, list_only = nil, false, nil, false
for _, a in ipairs(arg) do
  if a == "--lanes=check" then check_only = true
  elseif a == "--list" then list_only = true
  elseif a == "--freeze" then freeze_name = "NEXT"
  elseif a:match("^%-%-") then die("unknown flag: " .. a)
  elseif freeze_name == "NEXT" then freeze_name = a filter = filter or a
  elseif filter then die("one filter only")
  else filter = a end
end

local names = {}
do
  local f = io.popen("cd " .. shq(CASES) .. " && ls *.lua 2>/dev/null | sort")
  if not f then die("cannot read " .. CASES) end
  for n in f:lines() do
    local n = n:gsub("%.lua$", "")
    if n:sub(1, 1) ~= "_" then names[#names + 1] = n end
  end
  f:close()
end
if #names == 0 then die("no cases in " .. CASES) end

if filter then
  local kept = {}
  for _, n in ipairs(names) do
    if n:find(filter, 1, true) then kept[#kept + 1] = n end
  end
  if #kept == 0 then die("no case matches '" .. filter .. "'") end
  names = kept
end

if list_only then
  for _, n in ipairs(names) do
    local w = load_want(n)
    print(string.format("%-28s %s", n, w and ("want · matrix " .. w.matrix) or "probe (no .want)"))
  end
  os.exit(0)
end

HAVE54 = installed(LUA54)
HAVEJIT = installed(LUAJIT)

-- Card 1b: the stale-build guard. The rig grades whatever binary it
-- finds; a tree newer than that binary means the gate would grade a
-- build that is not this tree (STATUS 5.2 — a bare cargo build or
-- check touches neither the binary nor the runtime, and the gate runs
-- the stale ones green). Two faces, because the linking splits them:
-- target/release/alm is crates/alm-driver's bin over the alm library
-- and alm-abi, and it never embeds the runtime — libalm_rt.a is
-- linked by path at every --exe — so a runtime-only change rebuilds
-- the .a without relinking the binary (measured: cargo recompiled
-- alm-rt and left the binary's mtime alone). The binary's own sources
-- are guarded against the binary; crates/alm-rt is guarded against
-- libalm_rt.a. ALM_BIN opts out: whoever names the binary owns its
-- freshness. --list skips the guard: it runs nothing.
if not os.getenv("ALM_BIN") then
  local function newer_than(paths, expr)
    local f = io.popen("cd " .. shq(ROOT) .. " && find " .. paths .. " " .. expr
      .. " -print 2>/dev/null")
    local out = {}
    if f then
      for line in f:lines() do out[#out + 1] = line end
      f:close()
    end
    return out
  end
  local bin_stale = newer_than("src crates/alm-driver crates/alm-abi Cargo.toml Cargo.lock",
    "\\( -name '*.rs' -o -name 'Cargo.toml' -o -name 'Cargo.lock' \\) -newer " .. shq(ALM))
  local rtlib = ROOT .. "/target/release/libalm_rt.a"
  local rtf = io.open(rtlib, "r")
  if not rtf then
    die("no target/release/libalm_rt.a — run cargo build --release --workspace, or set ALM_BIN")
  end
  rtf:close()
  local rt_stale = newer_than("crates/alm-rt", "-type f -newer " .. shq(rtlib))
  local function summarize(list)
    local head = {}
    for i = 1, math.min(3, #list) do head[i] = list[i] end
    return #list .. " file" .. (#list == 1 and "" or "s") .. " ("
      .. table.concat(head, ", ") .. (#list > 3 and ", …)" or ")")
  end
  local msgs = {}
  if #bin_stale > 0 then
    msgs[#msgs + 1] = "the tree is newer than " .. ALM .. " — " .. summarize(bin_stale)
  end
  if #rt_stale > 0 then
    msgs[#msgs + 1] = "crates/alm-rt is newer than target/release/libalm_rt.a — "
      .. summarize(rt_stale)
  end
  if #msgs > 0 then
    die(table.concat(msgs, "\n")
      .. "\nthe gate would grade a build that is not this tree — run: "
      .. "cargo build --release --workspace (or set ALM_BIN)")
  end
end

if freeze_name then
  for _, n in ipairs(names) do
    local want_path = CASES .. "/" .. n .. ".want"
    local existing = io.open(want_path, "r")
    if existing and not os.getenv("RIG_FORCE") then
      if existing then existing:close() end
      print("SKIP   " .. n .. " — .want exists (set RIG_FORCE=1 to overwrite)")
    else
      if existing then existing:close() end
      local text = freeze_text(CASES .. "/" .. n .. ".lua", CATALOG)
      local f = assert(io.open(want_path, "w"))
      f:write(text)
      f:close()
      print("FROZE  " .. n)
      io.write(text)
    end
  end
  os.exit(0)
end

print(string.format("alm rig · %d cases · lua5.4 %s · luajit %s%s",
  #names,
  HAVE54 and "armed" or "MISSING",
  HAVEJIT and "armed" or "MISSING",
  check_only and " · check-only" or ""))

local fails, lanes_total, splits_named = 0, 0, 0
local unnamed_gated, unnamed_probe, probes = 0, 0, 0
for _, n in ipairs(names) do
  local want = load_want(n)
  local src = CASES .. "/" .. n .. ".lua"
  local prefer = want and want.split_id and { [want.split_id] = true } or nil
  local obs = observe(n, src, want and want.matrix or "full", check_only, CATALOG, prefer)
  lanes_total = lanes_total + #obs.details

  local problems, notes = {}, {}
  local add = function(s) problems[#problems + 1] = s end
  local note = function(s) notes[#notes + 1] = s end
  local probe_ice = {}
  if want then
    judge(want, obs, check_only, add, note)
  else
    probes = probes + 1
    for _, dt in ipairs(obs.details) do
      if dt.check.kind == "ice" then probe_ice[#probe_ice + 1] = dt end
    end
  end

  for _, dt in ipairs(obs.details) do
    if dt.v == "split:?" then
      if want then unnamed_gated = unnamed_gated + 1 else unnamed_probe = unnamed_probe + 1 end
    elseif dt.v:match("^split:") then
      splits_named = splits_named + 1
    end
  end

  print(string.format("  %-5s %-28s %d lanes · %s",
    want and (#problems > 0 and "FAIL" or "OK") or "PROBE",
    n, #obs.details, tally_line(obs.details)))

  if want and #problems > 0 then
    fails = fails + 1
    for pi, p in ipairs(problems) do
      if pi > 3 then print("        … " .. (#problems - 3) .. " more") break end
      print("        " .. (p:gsub("\n", "\n        ")))
    end
  elseif not want then
    if #probe_ice > 0 then
      fails = fails + 1 -- an aborting case cannot be green, even as a probe (Card 1a)
      local dt = probe_ice[1]
      print("        ICE on " .. #probe_ice .. " of " .. #obs.details .. " lanes (exit "
        .. (dt.check.code or "?") .. "):")
      print("        " .. (dt.check.err:gsub("\n", "\n        ")))
    else
      print("        ↑ freeze with: lua test.lua --freeze " .. n)
    end
  end
  for _, note in ipairs(notes) do
    print("        · " .. note)
  end
end

local verdict = fails == 0 and unnamed_gated == 0
print(string.format(
  "%s — %d cases · %d lanes · %d catalogued splits · %d unnamed (%d in probes) · %d probes",
  verdict and "ALL GREEN" or "RED",
  #names, lanes_total, splits_named, unnamed_gated + unnamed_probe, unnamed_probe, probes))
os.exit(verdict and 0 or 1)
