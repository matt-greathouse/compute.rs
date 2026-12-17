local runtime = ...


local json = __json
local json_array_mt = json.array_mt
function json.array(items) return setmetatable(items or {}, json_array_mt) end
local function is_array(value)
  if type(value) ~= "table" then return false end
  if getmetatable(value) == json_array_mt then return true end
  local count, max = 0, 0
  for key, _ in pairs(value) do
    if type(key) ~= "number" or key < 1 or key % 1 ~= 0 then
      return false
    end
    count = count + 1
    if key > max then max = key end
  end
  return count > 0 and count == max
end

local context = __context
if context.control_session == json.null then context.control_session = nil end

local function normalize(value)
  if type(value) ~= "table" then return value end
  local out = is_array(value) and json.array() or {}
  for key, item in pairs(value) do
    if key == "no_anchor" then
      out.anchor = not item
    elseif key == "no_humanize" then
      out.humanize = not item
    elseif key == "no_new_window" then
      out.new_window = not item
    elseif key == "no_new_instance" then
      out.new_instance = not item
    elseif key == "no_park_before_click" then
      out.park_before_click = not item
    elseif key == "instant" then
      if item then out.motion = "instant" end
    else
      out[key] = normalize(item)
    end
  end
  return out
end

local function merge(base, opts)
  local out = normalize(base or {})
  opts = normalize(opts or {})
  for key, value in pairs(opts) do
    out[key] = value
  end
  return out
end

local function option_value(opts, name, alias, default)
  if type(opts) ~= "table" then return default end
  local value = opts[name]
  if value == nil and alias ~= nil then
    value = opts[alias]
  end
  if value == nil then return default end
  return value
end

local function should_redact_key(key)
  local lowered = tostring(key):lower()
  return lowered == "apikey"
    or lowered == "api_key"
    or lowered == "authorization"
    or lowered == "baseurl"
    or lowered == "base_url"
    or lowered == "token"
    or lowered == "api_token"
    or lowered == "access_token"
    or lowered == "refresh_token"
    or lowered == "controlsession"
    or lowered == "control_session"
    or lowered:find("secret", 1, true) ~= nil
end

local function redacted(value)
  if type(value) ~= "table" then return value end
  local out = {}
  for key, item in pairs(value) do
    if should_redact_key(key) then
      out[key] = "<redacted>"
    else
      out[key] = redacted(item)
    end
  end
  return out
end

local function logging_enabled()
  local value = os.getenv("COMPUTE_LOG")
  if value == nil or value == "" then return true end
  value = tostring(value):lower()
  return value ~= "0" and value ~= "false" and value ~= "off" and value ~= "quiet"
end

local log_enabled = logging_enabled()
local log_file_path = os.getenv("COMPUTE_LOG_FILE")

local function short_string(value, limit)
  limit = limit or 160
  local text = tostring(value or "")
  text = text:gsub("\n", "\\n"):gsub("\r", "\\r")
  if #text > limit then
    return text:sub(1, limit - 3) .. "..."
  end
  return text
end

local function table_count(value)
  if type(value) ~= "table" then return 0 end
  local count = 0
  for _, _ in pairs(value) do
    count = count + 1
  end
  return count
end

local function compact_value(value, depth)
  depth = depth or 2
  local value_type = type(value)
  if value == nil then return "nil" end
  if value_type == "boolean" or value_type == "number" then return tostring(value) end
  if value_type == "string" then return '"' .. short_string(value, 120) .. '"' end
  if value_type ~= "table" then return tostring(value) end
  if depth <= 0 then return "{...}" end
  if type(value.__ac_image_path) == "string" then
    return "{image=" .. compact_value(value.__ac_image_path, 0) .. "}"
  end

  local parts = {}
  local keys = {}
  for key, _ in pairs(value) do
    keys[#keys + 1] = key
  end
  table.sort(keys, function(a, b) return tostring(a) < tostring(b) end)
  for _, key in ipairs(keys) do
    if #parts >= 6 then
      parts[#parts + 1] = "..."
      break
    end
    local item = value[key]
    if type(item) ~= "function" then
      parts[#parts + 1] = tostring(key) .. "=" .. compact_value(item, depth - 1)
    end
  end
  return "{" .. table.concat(parts, ", ") .. "}"
end

local function log_line(kind, message, fields)
  if not log_enabled then return end
  local parts = {}
  if type(fields) == "table" then
    local keys = {}
    for key, _ in pairs(fields) do
      keys[#keys + 1] = key
    end
    table.sort(keys, function(a, b) return tostring(a) < tostring(b) end)
    for _, key in ipairs(keys) do
      local value = fields[key]
      if value ~= nil and value ~= "" then
        if should_redact_key(key) then
          value = "<redacted>"
        else
          value = redacted(value)
        end
        parts[#parts + 1] = tostring(key) .. "=" .. compact_value(value, 2)
      end
    end
  end
  local suffix = #parts > 0 and ("  " .. table.concat(parts, " ")) or ""
  local line = string.format("[%s] compute %-9s %s%s\n", os.date("%H:%M:%S"), tostring(kind), tostring(message), suffix)
  io.stderr:write(line)
  io.stderr:flush()
  if log_file_path and log_file_path ~= "" then
    local file = io.open(log_file_path, "a")
    if file then
      file:write(line)
      file:close()
    end
  end
end

local function usage_fields(usage)
  if type(usage) ~= "table" then return {} end
  return {
    prompt_tokens = usage.prompt_tokens or usage.input_tokens,
    completion_tokens = usage.completion_tokens or usage.output_tokens,
    total_tokens = usage.total_tokens,
  }
end

local function count_tool_calls(message)
  local calls = type(message) == "table" and message.tool_calls or nil
  return type(calls) == "table" and #calls or 0
end

local function content_char_count(message)
  if type(message) ~= "table" then return 0 end
  local content = message.content
  if type(content) == "string" then return #content end
  if type(content) ~= "table" then return 0 end
  local count = 0
  for _, item in ipairs(content) do
    if type(item) == "table" and type(item.text) == "string" then
      count = count + #item.text
    elseif type(item) == "string" then
      count = count + #item
    end
  end
  return count
end

local function reasoning_char_count(message)
  if type(message) ~= "table" then return 0 end
  if type(message.reasoning_content) == "string" then return #message.reasoning_content end
  if type(message.reasoningContent) == "string" then return #message.reasoningContent end
  if type(message.reasoning) == "string" then return #message.reasoning end
  return 0
end

local function summarize_action_params(method, params)
  params = params or {}
  if method == "model.chat" then
    return {
      provider = params.provider,
      base_url = params.base_url,
      model = params.model,
      messages = type(params.messages) == "table" and #params.messages or nil,
      tools = type(params.tools) == "table" and #params.tools or nil,
      tool_choice = params.tool_choice,
      temperature = params.temperature,
      max_tokens = params.max_tokens or params.max_completion_tokens,
    }
  elseif method == "mouse.click" then
    return {
      target = params.target,
      rect = params.rect,
      button = params.button,
      count = params.click_count,
    }
  elseif method == "screen.capture" then
    return {
      max_dimension = params.max_dimension,
      frontmost_window_only = params.frontmost_window_only,
      path = params.path,
      region = params.x and { x = params.x, y = params.y, width = params.width, height = params.height } or nil,
    }
  elseif method == "keyboard.type" then
    return {
      chars = type(params.text) == "string" and #params.text or nil,
      paste = params.paste,
      target = params.target,
    }
  elseif method == "keyboard.press" then
    return { keys = params.keys, hold_ms = params.hold_ms }
  elseif method == "mouse.scroll" then
    return { dy = params.dy, dx = params.dx, target = params.target or params.at }
  elseif method == "desktop.wait" then
    return {
      frontmost = params.frontmost,
      stable_screen_ms = params.stable_screen_ms,
      delay_ms = params.delay_ms,
      timeout_ms = params.timeout_ms,
      poll_ms = params.poll_ms,
    }
  elseif method == "app.launch" then
    return { name = params.name }
  end
  return redacted(params)
end

local trace = json.array()
local ac = {
  vars = context.vars or {},
  trace = trace,
  json = json,
}
local deferred = {}

function ac.defer(fn)
  if type(fn) ~= "function" then
    error("ac.defer requires a function", 2)
  end
  deferred[#deferred + 1] = fn
  return fn
end

function ac.finally(fn)
  return ac.defer(fn)
end

local function run_deferred()
  local errors = {}
  for i = #deferred, 1, -1 do
    local fn = deferred[i]
    deferred[i] = nil
    local ok, err = xpcall(fn, tostring)
    if not ok then
      errors[#errors + 1] = tostring(err)
    end
  end
  return #errors == 0, errors
end

runtime.json = json
runtime.is_array = is_array
runtime.context = context
runtime.normalize = normalize
runtime.merge = merge
runtime.option_value = option_value
runtime.redacted = redacted
runtime.log_line = log_line
runtime.usage_fields = usage_fields
runtime.count_tool_calls = count_tool_calls
runtime.content_char_count = content_char_count
runtime.reasoning_char_count = reasoning_char_count
runtime.summarize_action_params = summarize_action_params
runtime.trace = trace
runtime.ac = ac
runtime.run_deferred = run_deferred
