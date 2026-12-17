local runtime = ...
local json = runtime.json
local context = runtime.context
local normalize = runtime.normalize
local redacted = runtime.redacted
local log_line = runtime.log_line
local summarize_action_params = runtime.summarize_action_params
local trace = runtime.trace
local ac = runtime.ac

local function dry_run_batch(steps)
  local results = {}
  local monotonic_ms = tonumber(context.monotonic_ms) or 0
  for i, step in ipairs(steps) do
    local data = {
      dry_run = true,
      method = step.method,
      params = step.params or {},
    }
    if step.method == "screen.capture" then
      data.path = data.params.path or "/tmp/compute-dry-run-screenshot.png"
      data.width = tonumber(data.params.max_dimension) or 1000
      data.height = math.floor(data.width * 0.75)
      data.capture_bounds = {
        available = true,
        x = 0,
        y = 0,
        width = data.width,
        height = data.height,
      }
      if data.params.frontmost_window_only == true then
        data.frontmost_window_bounds = data.capture_bounds
      end
    elseif step.method == "desktop.wait" then
      monotonic_ms = monotonic_ms + math.max(0, tonumber(data.params.delay_ms) or 0)
    end
    results[i] = {
      ok = true,
      id = step.id or ("step-" .. tostring(i)),
      data = data,
    }
  end
  return {
    ok = true,
    data = {
      results = results,
      requested = #steps,
      executed = #results,
      failed = 0,
      stopped_on_error = false,
      monotonic_ms = monotonic_ms,
    },
  }
end

function ac.batch(steps, opts)
  opts = opts or {}
  local normalized_steps = {}
  for i, step in ipairs(steps) do
    normalized_steps[i] = {
      id = step.id or ("step-" .. tostring(i)),
      method = assert(step.method, "batch step missing method"),
      params = normalize(step.params or {}),
    }
  end

  for _, step in ipairs(normalized_steps) do
    log_line("action", step.method, {
      id = step.id,
      params = summarize_action_params(step.method, step.params),
    })
  end

  local response
  if context.dry_run then
    response = dry_run_batch(normalized_steps)
  else
    response = __compute_batch(normalized_steps, context.control_session or "")
  end

  if response.data and tonumber(response.data.monotonic_ms) then
    context.monotonic_ms = tonumber(response.data.monotonic_ms)
  end
  trace[#trace + 1] = { kind = "batch", steps = redacted(normalized_steps), response = redacted(response) }
  local results = response.data and response.data.results or {}
  for i, result in ipairs(results) do
    local step = normalized_steps[i] or {}
    local diagnostic = type(result.data) == "table" and result.data or {}
    local desktop = type(diagnostic.after) == "table" and diagnostic.after
      or (type(diagnostic.before) == "table" and diagnostic.before or {})
    local frontmost = type(diagnostic.frontmost_app) == "table"
      and diagnostic.frontmost_app or {}
    log_line("action", result.ok and "ok" or "failed", {
      id = result.id or step.id,
      method = step.method,
      code = result.error and result.error.code,
      error = result.error,
      desktop_status = desktop.status,
      screen_locked = desktop.screen_locked,
      screen_saver_active = desktop.screen_saver_active,
      display_asleep = desktop.display_asleep,
      wake_forced = diagnostic.forced,
      wake_signal_sent = diagnostic.wake_signal_sent,
      frontmost_app = frontmost.name,
      frontmost_bundle = frontmost.bundle_id,
    })
  end
  if not opts.allow_error then
    if not response.ok then
      log_line("action", "batch failed", { error = response.error })
      error(response.error and response.error.message or "compute batch failed", 2)
    end
    for i, result in ipairs(response.data and response.data.results or {}) do
      if not result.ok then
        local step_id = result.id or ("step-" .. tostring(i))
        error("compute step " .. tostring(step_id) .. " failed: " .. tostring((type(result.error)=="table" and result.error.message or result.error) or result.code), 2)
      end
    end
  end
  return response
end

function ac.batch_result(response, id)
  for _, result in ipairs(response.data and response.data.results or {}) do
    if result.id == id then
      return result.data or result
    end
  end
  return {}
end

ac.value = {}
function ac.value.string(value, default)
  if value == nil then return default or "" end
  return tostring(value)
end
function ac.value.boolean(value, default)
  if value == nil and default ~= nil then return default == true end
  return value == true
end
function ac.value.array(items)
  return json.array(items or {})
end

ac.text = {}
function ac.text.trim(value)
  return tostring(value or ""):match("^%s*(.-)%s*$")
end
function ac.text.normalized(value)
  return ac.text.trim(value):gsub("%s+", " "):lower()
end
function ac.text.present(value)
  return ac.text.trim(value) ~= ""
end
function ac.text.equals(a, b)
  return ac.text.normalized(a) == ac.text.normalized(b)
end

ac.response = {}
function ac.response.data(response)
  return response and (response.data or response) or {}
end

ac.rect = {}
function ac.rect.normalize(rect)
  if type(rect) ~= "table" then return rect end
  if rect.left ~= nil or rect.top ~= nil or rect.right ~= nil or rect.bottom ~= nil then
    return rect
  end
  if rect[1] ~= nil and rect[2] ~= nil and rect[3] ~= nil and rect[4] ~= nil then
    return {
      left = tonumber(rect[1]),
      top = tonumber(rect[2]),
      right = tonumber(rect[3]),
      bottom = tonumber(rect[4]),
    }
  end
  return rect
end
function ac.rect.center(rect)
  rect = ac.rect.normalize(rect)
  local left = tonumber(rect and rect.left)
  local top = tonumber(rect and rect.top)
  local right = tonumber(rect and rect.right)
  local bottom = tonumber(rect and rect.bottom)
  if not left or not top or not right or not bottom or right <= left or bottom <= top then
    return nil
  end
  return {
    x = (left + right) / 2,
    y = (top + bottom) / 2,
    width = right - left,
    height = bottom - top,
  }
end
function ac.rect.valid(rect)
  return ac.rect.center(rect) ~= nil
end
function ac.rect.vertical_distance(a, b)
  local ca = ac.rect.center(a)
  local cb = ac.rect.center(b)
  if not ca or not cb then return nil end
  return math.abs(ca.y - cb.y)
end
function ac.rect.horizontal_gap(left_rect, right_rect)
  left_rect = ac.rect.normalize(left_rect)
  right_rect = ac.rect.normalize(right_rect)
  local right_edge = tonumber(left_rect and left_rect.right)
  local left_edge = tonumber(right_rect and right_rect.left)
  if not right_edge or not left_edge then return nil end
  return left_edge - right_edge
end

function ac.request(method, params, opts)
  opts = opts or {}
  local response = ac.batch({ { method = method, params = params or {} } }, { allow_error = true, allow_start = opts.allow_start })
  local result = response.data and response.data.results and response.data.results[1] or response
  if not opts.allow_error and not result.ok then
    if result.error and result.error.code == "permission_denied" then error(result.error, 2) end
    error("compute " .. tostring(method) .. " failed: " .. tostring((type(result.error)=="table" and result.error.message or result.error) or result.code), 2)
  end
  return result
end

function ac.ping() return ac.request("ping") end
function ac.monotonic_ms(refresh)
  if not context.dry_run then return math.floor(__clock() * 1000) end
  return tonumber(context.monotonic_ms) or 0
end
function ac.state() return ac.request("desktop.state") end
ac.permissions = setmetatable({
  open_settings = function(pane)
    return ac.request("desktop.open_permissions", pane and { pane = pane } or {})
  end,
}, {
  __call = function(_, opts) return ac.request("desktop.permissions", opts or {}) end,
})
function ac.capabilities() return ac.request("capabilities") end
function ac.schema() return ac.request("schema") end
