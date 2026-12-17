local runtime = ...
local json = runtime.json
local merge = runtime.merge
local ac = runtime.ac

ac.browser = {}
function ac.browser.open(url, opts)
  return ac.request("browser.open", merge({ url = url, new_window = true }, opts or {}))
end
function ac.browser.eval(script, opts)
  return ac.request("browser.inspect", merge({ script = script, read_only = true }, opts or {}), { allow_error = true })
end

-- Browser-backed semantic apps share one native managed-browser surface. A cold
-- launch uses Chromium's initial window; reuse creates a dedicated window when
-- no saved surface remains. The target id is persisted between Lua processes, while every
-- reuse is verified against both the native window and document.hasFocus().
-- Navigation and window creation remain native keyboard actions; CDP is used
-- only to inspect and bind the exact page that received those actions.
ac.browser.managed = {}

local function managed_browser_state_root()
  local separator = package.config:sub(1, 1)
  local configured = os.getenv("COMPUTE_HOME")
  if configured ~= nil and configured ~= "" then return configured, separator end
  local home = os.getenv("HOME") or os.getenv("USERPROFILE")
  if home ~= nil and home ~= "" then return home .. separator .. ".compute", separator end
  return os.getenv("TEMP") or os.getenv("TMPDIR") or os.getenv("TMP") or "/tmp", separator
end

local function managed_browser_state_path()
  local root, separator = managed_browser_state_root()
  -- The daemon creates its private app-data root before Lua apps run.
  return root .. separator .. "managed-browser-surfaces.json"
end

local function read_managed_browser_state()
  local file = io.open(managed_browser_state_path(), "r")
  if not file then return {} end
  local text = file:read("*a") or ""
  file:close()
  local ok, value = pcall(json.decode, text)
  if not ok or type(value) ~= "table" then return {} end
  return value
end

local function write_managed_browser_state(state)
  local file = io.open(managed_browser_state_path(), "w")
  if not file then return false end
  local ok = file:write(json.encode(state))
  file:close()
  return ok ~= nil
end

local function managed_browser_options(opts, extra)
  opts = opts or {}
  local options = {
    launch = false,
    read_only = true,
  }
  if opts.browser ~= nil then options.browser = opts.browser end
  if opts.profile ~= nil then options.profile = opts.profile end
  local host = opts.host or os.getenv("COMPUTE_CHROME_CDP_HOST")
  local port = opts.port or os.getenv("COMPUTE_CHROME_CDP_PORT")
  assert(not host or host == "" or host == "localhost" or host == "127.0.0.1", "Use a local browser connection")
  if port ~= nil and tostring(port) ~= "" then options.port = tonumber(port) end
  return merge(options, extra or {})
end

local function managed_window_active()
  local response = ac.request("window.active", {}, { allow_error = true })
  return response and response.ok and response.data and (response.data.window or response.data) or nil
end

local function managed_delay(ms)
  ac.request("desktop.wait", { delay_ms = ms, timeout_ms = ms }, { allow_error = true })
end

local function managed_wait(predicate, timeout_ms, interval_ms)
  local deadline = os.time() + math.max(1, math.ceil((tonumber(timeout_ms) or 5000) / 1000))
  repeat
    local ok, value = pcall(predicate)
    if ok and value then return value end
    managed_delay(math.max(50, tonumber(interval_ms) or 150))
  until os.time() >= deadline
  return nil
end

local function managed_bounds_contains(outer, inner)
  if type(outer) ~= "table" or type(inner) ~= "table" or
      outer.available ~= true or inner.available ~= true then return false end
  local ox, oy = tonumber(outer.x), tonumber(outer.y)
  local ow, oh = tonumber(outer.width), tonumber(outer.height)
  local ix, iy = tonumber(inner.x), tonumber(inner.y)
  local iw, ih = tonumber(inner.width), tonumber(inner.height)
  if not ox or not oy or not ow or not oh or not ix or not iy or not iw or not ih then return false end
  return ix >= ox and iy >= oy and ix + iw <= ox + ow and iy + ih <= oy + oh
end

local function managed_submit_filled_proxy_auth(browser_pid, proxy_configured)
  -- Proxy configuration is the user's consent to this narrow browser-chrome
  -- helper. Never infer a credential prompt from arbitrary page content alone.
  if proxy_configured ~= true then return false end
  local snapshot = ac.request("screen.snapshot", {
    interactive_only = false,
    max_depth = 10,
    max_nodes = 200,
  }, { allow_error = true })
  if not snapshot or not snapshot.ok or not snapshot.data then return false end
  local frontmost = snapshot.data.frontmost_app or {}
  if tonumber(frontmost.pid) ~= tonumber(browser_pid) then return false end

  local dialog_bounds = {}
  for _, ref in ipairs(snapshot.data.refs or {}) do
    local role = tostring(ref.role or ""):lower()
    if role:find("dialog", 1, true) or role:find("sheet", 1, true) then
      if ref.bounds and ref.bounds.available == true then
        table.insert(dialog_bounds, ref.bounds)
      end
    end
  end

  -- Chromium does not consistently expose its native HTTP Basic Auth prompt
  -- as AXDialog/AXSheet. Some versions flatten it into the focused window's
  -- accessibility tree. Retain dialog containment when available, but allow
  -- the exact proxy-auth signature below to identify the flattened variant.
  local function in_auth_scope(ref)
    if #dialog_bounds == 0 then return true end
    for _, bounds in ipairs(dialog_bounds) do
      if managed_bounds_contains(bounds, ref.bounds) then return true end
    end
    return false
  end

  local snapshot_text = tostring(snapshot.data.text or ""):lower()
  local proxy_prompt = snapshot_text:find("the proxy ", 1, true) ~= nil and
    snapshot_text:find("requires a username and password", 1, true) ~= nil
  local cancel_button = false
  local sign_in_target = ""
  local filled_fields = 0
  for _, ref in ipairs(snapshot.data.refs or {}) do
    if in_auth_scope(ref) then
      local role = tostring(ref.role or ""):lower()
      local name = tostring(ref.name or "")
      local value = tostring(ref.value or "")
      local text = (name .. " " .. value):lower()
      if text:find("the proxy ", 1, true) and
          text:find("requires a username and password", 1, true) then
        proxy_prompt = true
      elseif (role:find("textfield", 1, true) or
              role:find("textarea", 1, true) or
              role:find("secure", 1, true)) and value ~= "" then
        filled_fields = filled_fields + 1
      elseif role:find("button", 1, true) and name:lower() == "cancel" then
        cancel_button = true
      elseif role:find("button", 1, true) and name:lower() == "sign in" then
        sign_in_target = tostring(ref.display_ref or ref.ref or "")
      end
    end
  end
  if not proxy_prompt or not cancel_button or filled_fields < 2 or sign_in_target == "" then
    return false
  end
  if sign_in_target:sub(1, 1) ~= "@" then sign_in_target = "@" .. sign_in_target end
  local clicked = ac.request("mouse.click", {
    target = sign_in_target,
    button = "left",
    click_count = 1,
  }, { allow_error = true })
  return clicked and clicked.ok == true
end

local function managed_target_is_focused(record, opts)
  if type(record) ~= "table" or tostring(record.target_id or "") == "" then return false end
  local result = ac.browser.eval("document.hasFocus()", managed_browser_options(opts, {
    target_id = tostring(record.target_id),
    launch = false,
  }))
  return result and result.ok and result.data and result.data.value == true and result or false
end

local function reuse_managed_browser_surface(record, opts)
  if type(record) ~= "table" or tostring(record.window_id or "") == "" then return nil end
  local exists = ac.browser.eval("location.href", managed_browser_options(opts, {
    target_id = tostring(record.target_id or ""),
    launch = false,
  }))
  if not exists or not exists.ok then return nil end
  local resolved_browser = tostring(exists.data and exists.data.browser or "")
  local resolved_profile = tostring(exists.data and exists.data.profile or "")
  if tostring(record.browser or "") ~= "" and tostring(record.browser) ~= resolved_browser then return nil end
  if tostring(record.profile or "") ~= "" and tostring(record.profile) ~= resolved_profile then return nil end

  local activated = ac.request("window.activate", { id = tostring(record.window_id) }, { allow_error = true })
  if not activated or not activated.ok then return nil end
  local active = managed_wait(function()
    local window = managed_window_active()
    return window and tostring(window.id or "") == tostring(record.window_id) and window or false
  end, opts.focus_timeout_ms or 5000, 150)
  if not active then return nil end

  local focused = managed_target_is_focused(record, opts)
  if not focused then
    -- Escape releases Chrome UI such as the omnibox without changing page DOM.
    ac.request("keyboard.press", { keys = "escape", hold_ms = 40 }, { allow_error = true })
    focused = managed_wait(function()
      return managed_target_is_focused(record, opts)
    end, 2000, 150)
  end
  if not focused then return nil end
  return {
    target_id = tostring(record.target_id),
    window_id = tostring(record.window_id),
    browser_pid = tonumber(record.browser_pid),
    browser = resolved_browser,
    profile = resolved_profile,
    current_url = tostring(focused.data and focused.data.target_url or exists.data and exists.data.value or ""),
    reused = true,
  }
end

function ac.browser.managed.clear(name)
  local key = tostring(name or "web.primary")
  local state = read_managed_browser_state()
  state[key] = nil
  write_managed_browser_state(state)
  return { ok = true, data = { name = key, cleared = true } }
end

function ac.browser.managed.ensure(opts)
  opts = opts or {}
  local name = tostring(opts.name or "web.primary")
  local start_url = tostring(opts.start_url or "")
  if start_url:find("%c") or not start_url:match("^https?://") then
    return { ok = false, code = "invalid_managed_browser", error = "managed browser start_url must be an absolute HTTP(S) URL" }
  end
  local state = read_managed_browser_state()
  local reused = reuse_managed_browser_surface(state[name], opts)
  if reused then
    reused.name = name
    state[name] = {
      target_id = reused.target_id,
      window_id = reused.window_id,
      browser_pid = reused.browser_pid,
      browser = reused.browser,
      profile = reused.profile,
    }
    write_managed_browser_state(state)
    return { ok = true, data = reused }
  end

  local bootstrap = ac.browser.eval("location.href", managed_browser_options(opts, {
    target_id = "",
    target_url_prefix = "",
    target_title = "",
    launch = opts.launch ~= false,
    native_window = true,
  }))
  if not bootstrap or not bootstrap.ok or not bootstrap.data then
    return bootstrap or { ok = false, code = "browser_debug_unavailable", error = "managed browser inspection is unavailable" }
  end
  local browser_pid = tonumber(bootstrap.data.browser_pid)
  if not browser_pid or browser_pid <= 0 then
    return { ok = false, code = "browser_pid_unavailable", error = "the managed browser did not report its process id" }
  end

  local activated = ac.request("app.activate", { pid = browser_pid }, { allow_error = true })
  if not activated or not activated.ok then
    return { ok = false, code = "browser_focus_failed", error = "could not activate the managed browser process" }
  end
  local window = managed_wait(function()
    local window = managed_window_active()
    return window and tonumber(window.pid) == browser_pid and window or false
  end, opts.focus_timeout_ms or 7000, 150)
  if not window or tostring(window.id or "") == "" then
    return { ok = false, code = "browser_window_unavailable", error = "the managed browser did not expose an active window" }
  end

  local auto_proxy_auth = opts.auto_submit_proxy_auth == true or
    (opts.auto_submit_proxy_auth ~= false and bootstrap.data.proxy_configured == true)
  local proxy_auth_submitted = managed_submit_filled_proxy_auth(browser_pid, auto_proxy_auth)
  if proxy_auth_submitted then
    managed_delay(200)
  end

  local expected_prefix = tostring(opts.start_url_prefix or start_url)
  local focused_existing = ac.browser.eval("location.href", managed_browser_options(opts, {
    target_id = "",
    target_url_prefix = expected_prefix,
    target_title = "",
    target_focused = true,
    launch = false,
  }))
  if focused_existing and focused_existing.ok and focused_existing.data then
    local current_url = tostring(focused_existing.data.value or focused_existing.data.target_url or "")
    local record = {
      target_id = tostring(focused_existing.data.target_id or ""),
      window_id = tostring(window.id or ""),
      browser_pid = browser_pid,
      browser = tostring(focused_existing.data.browser or bootstrap.data.browser or ""),
      profile = tostring(focused_existing.data.profile or bootstrap.data.profile or ""),
    }
    if record.target_id ~= "" and record.window_id ~= "" then
      state[name] = record
      write_managed_browser_state(state)
      return { ok = true, data = {
        name = name,
        target_id = record.target_id,
        window_id = record.window_id,
        browser_pid = record.browser_pid,
        browser = record.browser,
        profile = record.profile,
        current_url = current_url,
        reused = true,
      } }
    end
  end

  if bootstrap.data.launched ~= true and opts.new_window ~= false then
    local before_id = tostring(window.id or "")
    local created = ac.request("keyboard.press", { keys = { "primary", "n" }, hold_ms = 40 }, { allow_error = true })
    if not created or not created.ok then
      return { ok = false, code = "browser_window_create_failed", error = "could not create a managed browser window" }
    end
    window = managed_wait(function()
      local candidate = managed_window_active()
      return candidate and tonumber(candidate.pid) == browser_pid and
        tostring(candidate.id or "") ~= "" and tostring(candidate.id) ~= before_id and candidate or false
    end, opts.create_timeout_ms or 7000, 150)
    if not window then
      return { ok = false, code = "browser_window_create_failed", error = "the managed browser did not create a new window" }
    end
  end

  local selected_address = ac.request("keyboard.press", { keys = { "primary", "l" }, hold_ms = 40, focus_pid = browser_pid }, { allow_error = true })
  if not selected_address or not selected_address.ok then
    return { ok = false, code = "browser_navigation_failed", error = "could not focus the managed browser address bar" }
  end
  managed_delay(80)
  local typed = ac.request("keyboard.type", { text = start_url, paste = true, hold_ms = 20, focus_pid = browser_pid }, { allow_error = true })
  if not typed or not typed.ok then
    return { ok = false, code = "browser_navigation_failed", error = "could not type the managed browser start URL" }
  end
  managed_delay(80)
  local submitted = ac.request("keyboard.press", { keys = "enter", hold_ms = 40, focus_pid = browser_pid }, { allow_error = true })
  if not submitted or not submitted.ok then return { ok = false, code = "browser_navigation_failed", error = "could not submit the URL" } end

  local selected = managed_wait(function()
    local result = ac.browser.eval("location.href", managed_browser_options(opts, {
      target_id = "",
      target_url_prefix = "",
      target_title = "",
      target_focused = true,
      launch = false,
    }))
    if not result or not result.ok or not result.data then
      if auto_proxy_auth and not proxy_auth_submitted then
        proxy_auth_submitted = managed_submit_filled_proxy_auth(browser_pid, true)
      end
      return false
    end
    local current_url = tostring(result.data.value or result.data.target_url or "")
    if expected_prefix ~= "" and current_url:sub(1, #expected_prefix) ~= expected_prefix then return false end
    return result
  end, opts.navigation_timeout_ms or 15000, 200)
  if not selected then
    return { ok = false, code = "browser_target_not_found", error = "could not bind the focused tab in the managed browser window" }
  end

  local record = {
    target_id = tostring(selected.data.target_id or ""),
    window_id = tostring(window.id or ""),
    browser_pid = browser_pid,
    browser = tostring(selected.data.browser or bootstrap.data.browser or ""),
    profile = tostring(selected.data.profile or bootstrap.data.profile or ""),
  }
  if record.target_id == "" or record.window_id == "" then
    return { ok = false, code = "browser_target_not_found", error = "managed browser surface did not expose stable target and window ids" }
  end
  state[name] = record
  write_managed_browser_state(state)
  return { ok = true, data = {
    name = name,
    target_id = record.target_id,
    window_id = record.window_id,
    browser_pid = record.browser_pid,
    browser = record.browser,
    profile = record.profile,
    current_url = tostring(selected.data.value or selected.data.target_url or ""),
    reused = false,
  } }
end

function ac.browser.managed.focus(opts)
  return ac.browser.managed.ensure(merge(opts or {}, { new_window = false }))
end

local function managed_navigation_current_url(target_id, opts)
  local result = ac.browser.eval("location.href", managed_browser_options(opts, {
    target_id = tostring(target_id or ""),
    target_url_prefix = "",
    target_title = "",
    launch = false,
  }))
  if not result or not result.ok or not result.data then return nil, result end
  return tostring(result.data.value or result.data.target_url or ""), result
end

local function managed_navigation_normalize_url(url)
  url = tostring(url or ""):gsub("#.*$", "")
  local scheme, authority, remainder = url:match("^([Hh][Tt][Tt][Pp][Ss]?)://([^/?]*)(.*)$")
  if not scheme then return url end
  scheme = scheme:lower()
  authority = authority:lower()
  if scheme == "http" then
    authority = authority:gsub(":80$", "")
  elseif scheme == "https" then
    authority = authority:gsub(":443$", "")
  end
  local path, query = remainder:match("^([^?]*)(.*)$")
  path = tostring(path or ""):gsub("/+$", "")
  if path == "" then path = "/" end
  return scheme .. "://" .. authority .. path .. tostring(query or "")
end

local function managed_navigation_matches(current_url, expected_url, opts)
  if managed_navigation_normalize_url(current_url) ==
      managed_navigation_normalize_url(expected_url) then return true end
  if type(opts.navigation_url_matches) == "function" then
    local ok, matched = pcall(opts.navigation_url_matches, current_url, expected_url)
    if ok and matched == true then return true end
  end
  return false
end

local function managed_navigation_reached(target_id, expected_url, opts)
  local timeout_ms = tonumber(opts.navigation_attempt_timeout_ms) or 2500
  local function inspect()
    local current_url = managed_navigation_current_url(target_id, opts)
    if current_url ~= nil and
        managed_navigation_matches(current_url, expected_url, opts) then return current_url end
    return false
  end
  if timeout_ms <= 0 then return inspect() or nil end
  return managed_wait(inspect, timeout_ms, opts.navigation_poll_ms or 100)
end

local function managed_navigation_input(url, paste)
  local selected = ac.request("keyboard.press", {
    keys = { "primary", "l" },
    hold_ms = 40,
  }, { allow_error = true })
  if not selected or not selected.ok then return false, selected end
  managed_delay(80)
  local typed = ac.request("keyboard.type", {
    text = url,
    paste = paste == true,
    hold_ms = paste == true and 20 or 1,
  }, { allow_error = true })
  if not typed or not typed.ok then return false, typed end
  managed_delay(80)
  local submitted = ac.request("keyboard.press", {
    keys = "enter",
    hold_ms = 40,
  }, { allow_error = true })
  if not submitted or not submitted.ok then return false, submitted end
  return true, submitted
end

local function managed_navigation_success(surface, previous_url, current_url, attempts)
  local data = merge(surface or {}, {
    previous_url = previous_url,
    current_url = current_url,
    attempts = attempts,
    retried = attempts > 1,
    navigated = current_url ~= previous_url,
  })
  return { ok = true, data = data }
end

function ac.browser.managed.navigate(url, opts)
  opts = opts or {}
  url = tostring(url or "")
  if url:find("%c") or not url:match("^https?://") then
    return {
      ok = false,
      code = "invalid_managed_browser",
      error = "managed browser navigation URL must be an absolute HTTP(S) URL",
    }
  end

  local focused = ac.browser.managed.focus(opts)
  if not focused or not focused.ok or not focused.data then return focused end
  local surface = focused.data
  local target_id = tostring(surface.target_id or "")
  local previous_url = managed_navigation_current_url(target_id, opts)
  if target_id == "" or previous_url == nil then
    return {
      ok = false,
      code = "browser_navigation_failed",
      error = "could not inspect the exact managed browser target before navigation",
      data = merge(surface, { current_url = tostring(surface.current_url or ""), attempts = 0 }),
    }
  end
  if managed_navigation_matches(previous_url, url, opts) then
    return managed_navigation_success(surface, previous_url, previous_url, 0)
  end

  local first_dispatched = managed_navigation_input(url, true)
  if first_dispatched then
    local current_url = managed_navigation_reached(target_id, url, opts)
    if current_url then
      return managed_navigation_success(surface, previous_url, current_url, 1)
    end
  end

  -- A successful SendInput call does not prove Chrome consumed it. Rebind and
  -- refocus the persisted target before retrying without the clipboard path.
  local refocused = ac.browser.managed.focus(opts)
  if refocused and refocused.ok and refocused.data then
    surface = refocused.data
    target_id = tostring(surface.target_id or target_id)
  end
  local observed_url = managed_navigation_current_url(target_id, opts) or previous_url
  if managed_navigation_matches(observed_url, url, opts) then
    return managed_navigation_success(surface, previous_url, observed_url, 1)
  end

  local second_dispatched = managed_navigation_input(url, false)
  if second_dispatched then
    local current_url = managed_navigation_reached(target_id, url, opts)
    if current_url then
      return managed_navigation_success(surface, previous_url, current_url, 2)
    end
  end

  observed_url = managed_navigation_current_url(target_id, opts) or observed_url
  return {
    ok = false,
    code = "browser_navigation_failed",
    error = "managed browser stayed at " .. tostring(observed_url) ..
      "; expected navigation to " .. url,
    data = merge(surface, {
      previous_url = previous_url,
      current_url = observed_url,
      expected_url = url,
      attempts = 2,
      retried = true,
    }),
  }
end
