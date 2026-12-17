local runtime = ...
local json = runtime.json
local is_array = runtime.is_array
local context = runtime.context
local redacted = runtime.redacted
local log_line = runtime.log_line
local trace = runtime.trace
local ac = runtime.ac

local function jsonable_copy(value)
  local value_type = type(value)
  if value_type == "nil" or value_type == "boolean" or value_type == "number" or value_type == "string" then
    return value
  end
  if value_type ~= "table" then
    return nil
  end
  local out = {}
  for key, item in pairs(value) do
    if type(item) ~= "function" then
      local copied = jsonable_copy(item)
      if copied ~= nil then
        out[key] = copied
      end
    end
  end
  return out
end

local function has_schema_type(value)
  return type(value) == "table" and type(value.type) == "string"
end

local function field_map_to_schema(fields, include_required)
  local schema = {
    type = "object",
    properties = {},
    additionalProperties = false,
  }
  local required = {}
  for name, field in pairs(fields or {}) do
    if type(field) == "table" then
      local property = jsonable_copy(field) or {}
      if property.required then
        required[#required + 1] = name
      end
      property.required = nil
      schema.properties[name] = property
    end
  end
  table.sort(required)
  if include_required and #required > 0 then
    schema.required = required
  end
  return schema
end

local function normalize_schema(value, include_required)
  if has_schema_type(value) then
    return jsonable_copy(value)
  end
  return field_map_to_schema(value or {}, include_required)
end

ac.schemas = {}
function ac.schemas.rect()
  return {
    type = "object",
    description = "Pixel rectangle in the latest screenshot image.",
    properties = {
      left = { type = "number", minimum = 0, description = "Left edge in screenshot pixels." },
      top = { type = "number", minimum = 0, description = "Top edge in screenshot pixels." },
      right = { type = "number", minimum = 0, description = "Right edge in screenshot pixels." },
      bottom = { type = "number", minimum = 0, description = "Bottom edge in screenshot pixels." },
    },
    required = { "bottom", "left", "right", "top" },
    additionalProperties = false,
  }
end
function ac.schemas.rect_like()
  return {
    type = "object",
    description = "Rectangle as {left, top, right, bottom}; arrays [left, top, right, bottom] are accepted.",
  }
end
function ac.schemas.array(items)
  return {
    type = "array",
    items = jsonable_copy(items or {}),
  }
end
function ac.schemas.object(fields, opts)
  opts = opts or {}
  return normalize_schema(fields or {}, opts.required ~= false)
end

local AppDefinition = {}
AppDefinition.__index = AppDefinition

local function register(self, name, spec)
  if type(name) ~= "string" or name == "" then
    error("command requires a non-empty command name", 2)
  end
  if type(spec) ~= "table" then
    error("command requires a command spec table", 2)
  end
  if type(spec.run) ~= "function" then
    error("command " .. name .. " requires a run function", 2)
  end
  if not name:match("^[%w_-]+$") or name:match("^compute_") or self.commands[name] then
    error("invalid, reserved or duplicate command: " .. name, 2)
  end
  if self.commands[name] == nil then
    self.command_order[#self.command_order + 1] = name
  end
  self.commands[name] = spec
  return self
end

local function app_schema(app)
  local commands = {}
  for _, name in ipairs(app.command_order or {}) do
    local spec = app.commands[name] or {}
    local command_schema = {
      description = spec.description or "",
      input = normalize_schema(spec.input or {}, true),
    }
    if spec.output ~= nil then
      command_schema.output =
        normalize_schema(spec.output, false)
    end
    commands[name] = command_schema
  end
  local schema = {
    name = app.name or "",
    title = app.title or app.name or "",
    version = app.version or "",
    commands = commands,
  }
  if app.description then
    schema.description = app.description
  end
  return schema
end

local validate_value = __validate
local function validate_mcp_result(value, path)
  path = path or "result"
  if type(value) ~= "table" or value.__ac_mcp_result ~= true then
    return false, path .. " must be an MCP result"
  end
  local allowed = {
    __ac_mcp_result = true,
    text = true,
    structured = true,
    images = true,
  }
  for name, _ in pairs(value) do
    if not allowed[name] then
      return false, path .. "." .. tostring(name) .. " is not allowed"
    end
  end
  if type(value.text) ~= "string" then
    return false, path .. ".text must be a string"
  end
  if type(value.structured) ~= "table" or is_array(value.structured) then
    return false, path .. ".structured must be an object"
  end
  if type(value.images) ~= "table" or
      (next(value.images) ~= nil and not is_array(value.images)) then
    return false, path .. ".images must be an array"
  end
  for index, image in ipairs(value.images) do
    if type(image) ~= "table" then
      return false, path .. ".images[" .. tostring(index) .. "] must be an object"
    end
    for name, _ in pairs(image) do
      if name ~= "path" and name ~= "mime_type" then
        return false, path .. ".images[" .. tostring(index) .. "]." ..
          tostring(name) .. " is not allowed"
      end
    end
    if type(image.path) ~= "string" or image.path == "" then
      return false, path .. ".images[" .. tostring(index) .. "].path must be a non-empty string"
    end
    if image.mime_type ~= "image/png" and image.mime_type ~= "image/jpeg" then
      return false, path .. ".images[" .. tostring(index) ..
        "].mime_type must be image/png or image/jpeg"
    end
  end
  return true, value
end

local function write_json_file(path, value)
  __compute_write_json(path, json.encode(value) .. "\n")
end

local function write_bytes_file(path, value)
  local file, open_error = io.open(path, "wb")
  if not file then
    error("could not open " .. tostring(path) .. ": " .. tostring(open_error))
  end
  local ok, write_error = file:write(value)
  if not ok then
    file:close()
    os.remove(path)
    error("could not write " .. tostring(path) .. ": " .. tostring(write_error))
  end
  local closed, close_error = file:close()
  if not closed then
    os.remove(path)
    error("could not close " .. tostring(path) .. ": " .. tostring(close_error))
  end
end

local function split_artifact_filename(name)
  local stem, extension = name:match("^(.*)(%.[^%.]+)$")
  if not stem or #extension > 16 then
    return name, ""
  end
  return stem, extension
end

local function artifact_filename(value)
  local name = tostring(value or "")
  name = name:gsub("[/\\]", "-")
  name = name:gsub("[^%w%._%-]", "-")
  name = name:gsub("^%.+", "")
  name = name:gsub("%-+", "-")
  if name == "" then name = "artifact.bin" end
  local stem, extension = split_artifact_filename(name)
  local upper_stem = stem:upper()
  if upper_stem == "CON" or upper_stem == "PRN" or upper_stem == "AUX" or
      upper_stem == "NUL" or upper_stem:match("^COM[1-9]$") or
      upper_stem:match("^LPT[1-9]$") then
    stem = "_" .. stem
  end
  local max_stem_length = math.max(1, 180 - #extension)
  return stem:sub(1, max_stem_length) .. extension
end

local function artifact_output_filename(filename, namespace, sequence)
  local stem, extension = split_artifact_filename(filename)
  local suffix = "-" .. namespace .. "-" .. tostring(sequence)
  local max_stem_length = math.max(1, 96 - #extension - #suffix)
  return stem:sub(1, max_stem_length) .. suffix .. extension
end

local function read_json_file(path)
  local file = io.open(path, "r")
  if not file then return nil end
  local text = file:read("*a")
  file:close()
  if text == nil or text == "" then return nil end
  local ok, decoded = pcall(function() return json.decode(text) end)
  if not ok then return nil end
  return decoded
end

local function make_app_context(command_name, input)
  local operation_dir = context.vars and context.vars.__ac_operation_dir or nil
  local artifacts_dir = context.vars and context.vars.__ac_artifacts_dir or nil
  local artifacts_dir_error = context.vars and context.vars.__ac_artifacts_dir_error or nil
  local artifact_namespace = tostring(
    context.vars and context.vars.__ac_artifact_namespace or "")
  artifact_namespace = artifact_namespace:gsub("[^%w%-]", "-"):sub(1, 64)
  if artifact_namespace == "" then
    artifact_namespace = tostring(os.time()) .. "-" ..
      tostring({}):gsub("[^%w]", "")
  end
  local artifact_sequence = 0
  local path_separator = package.config:sub(1, 1)
  local ctx = {
    command = command_name,
    input = input,
    progress_history = json.array(),
    state_table = {},
  }
  ctx.desktop = {
    launch = function(_, name) return ac.app.launch({name=name}).data end,
    wait_for_app = function(_, name, opts) return ac.wait_frontmost(name, opts).data end,
    snapshot = function(_, opts) return ac.snapshot(opts).data end,
  }
  ctx.keyboard = {
    type = function(_, text, opts) return ac.type(text, opts).data end,
    press = function(_, keys, opts) return ac.press(keys, opts).data end,
  }
  function ctx:progress(value)
    self.progress_history[#self.progress_history + 1] = value
    trace[#trace + 1] = { kind = "progress", value = redacted(value) }
    log_line("progress", value and value.step or "update", redacted(value))
    if operation_dir and operation_dir ~= "" then
      pcall(write_json_file, operation_dir .. "/progress.json", value)
    end
    return value
  end
  function ctx:trace(name, value)
    trace[#trace + 1] = { kind = "trace", name = tostring(name), value = redacted(value) }
    return value
  end
  local function copy_metadata(value)
    local copy = {}
    if type(value) == "table" then
      for key, field in pairs(value) do copy[key] = field end
    end
    return copy
  end
  local function record_artifact(path, metadata)
    local entry = { path = path, metadata = metadata }
    trace[#trace + 1] = { kind = "artifact", value = redacted(entry) }
    return entry
  end
  function ctx:artifact(path, metadata)
    return record_artifact(tostring(path or ""), copy_metadata(metadata))
  end
  function ctx:artifact_bytes(bytes, metadata)
    metadata = copy_metadata(metadata)
    local path = ""
    if not artifacts_dir or artifacts_dir == "" then
      metadata.writeError = tostring(
        artifacts_dir_error or "artifact directory is unavailable")
    else
      artifact_sequence = artifact_sequence + 1
      local filename = artifact_output_filename(
        artifact_filename(metadata.filename),
        artifact_namespace,
        artifact_sequence)
      local output_path = artifacts_dir .. path_separator .. filename
      local ok, write_error = pcall(
        write_bytes_file,
        output_path,
        tostring(bytes or ""))
      if ok then
        path = output_path
      else
        metadata.writeError = tostring(write_error)
        os.remove(output_path)
      end
    end
    return record_artifact(path, metadata)
  end
  function ctx:screenshot(options)
    return ac.screenshot(nil, options or {})
  end
  function ctx:cancelled()
    if not operation_dir or operation_dir == "" then return false end
    local marker = io.open(operation_dir .. "/cancel", "r")
    if not marker then return false end
    marker:close()
    return true
  end
  function ctx:request_approval(spec)
    spec = spec or {}
    local function fail(code, message) return nil, { code = code, message = message } end
    local op = operation_dir and operation_dir ~= "" and read_json_file(operation_dir .. "/operation.json")
    if not op or not op.background then
      return fail("approval_requires_async", "approval requests require an asynchronous app operation")
    end
    local title = ac.text.trim(ac.value.string(spec.title))
    local reason = ac.text.trim(ac.value.string(spec.reason))
    local action = ac.text.trim(ac.value.string(spec.action))
    local risk = ac.text.trim(ac.value.string(spec.risk))
    if title == "" or reason == "" or action == "" then
      return fail("invalid_input", "approval title, reason, and action are required")
    end
    if risk == "" then risk = "other" end
    local allowed_risks = {
      communication = true,
      destructive = true,
      external_side_effect = true,
      financial = true,
      security = true,
      other = true,
    }
    if not allowed_risks[risk] then
      return fail("invalid_input", "approval risk must be communication, destructive, external_side_effect, financial, security, or other")
    end
    local timeout_ms = tonumber(spec.timeout_ms) or 600000
    timeout_ms = math.max(1000, math.min(3600000, math.floor(timeout_ms)))
    local approval_id = "apr_" .. tostring(os.time()) .. "_" .. tostring(math.random(100000, 999999))
    local approval_path = operation_dir .. "/approval.json"
    local requested_at = os.time()
    local request = {
      id = approval_id,
      status = "pending",
      title = title,
      reason = reason,
      action = action,
      risk = risk,
      requested_at = requested_at,
      expires_at = requested_at + math.ceil(timeout_ms / 1000),
    }
    if type(spec.details) == "table" then request.details = spec.details end
    local control_opts = context.active_control_opts
    local had_control = context.managed_lease and type(context.control_session) == "string" and context.control_session ~= ""
    if had_control then
      local released = ac.session.release()
      if not released or not released.ok then
        if released and released.error and released.error.code == "operation_cancelled" then
          return fail("operation_cancelled", "operation cancelled before awaiting approval")
        end
        return fail("approval_release_failed", tostring(released and (released.error and released.error.message) or "could not release desktop control"))
      end
    end
    local function restore_control()
      if not had_control then return true end
      local resumed = ac.session.resume(type(control_opts) == "table" and control_opts or {})
      if not resumed or not resumed.ok then
        return fail("approval_resume_failed", tostring(resumed and (resumed.error and resumed.error.message) or "could not reacquire desktop control"))
      end
      return true
    end

    -- A visible pending approval means the workflow has already let go of desktop control.
    local wrote, write_error = pcall(write_json_file, approval_path, request)
    if not wrote then
      local restored, restore_error = restore_control()
      if not restored then return nil, restore_error end
      return fail("approval_write_failed", tostring(write_error or "could not persist approval request"))
    end
    self:progress({
      step = "waiting-for-approval",
      approval = request,
    })

    local wait_started = ac.monotonic_ms(true)
    local deadline = wait_started + timeout_ms
    local response = nil
    repeat
      if self:cancelled() then
        self._ac_paused_ms = (tonumber(self._ac_paused_ms) or 0) + (ac.monotonic_ms() - wait_started)
        return fail("operation_cancelled", "operation cancelled while awaiting approval")
      end
      local current = read_json_file(approval_path)
      if type(current) == "table" and current.id == approval_id and current.status ~= "pending" then
        response = current
        break
      end
      -- Cancellation can interrupt desktop.wait between approval polls.
      local waited, err = pcall(ac.sleep, 250)
      if not waited and not self:cancelled() then error(err, 0) end
    until waited and ac.monotonic_ms() >= deadline
    self._ac_paused_ms = (tonumber(self._ac_paused_ms) or 0) + (ac.monotonic_ms() - wait_started)

    if not response then
      local current = read_json_file(approval_path)
      if type(current) == "table" and current.id == approval_id and current.status ~= "pending" then
        response = current
      end
    end
    if not response then
      request.status = "expired"
      request.responded_at = os.time()
      pcall(write_json_file, approval_path, request)
      local restored, restore_error = restore_control()
      if not restored then return nil, restore_error end
      return fail("approval_timeout", "approval request timed out")
    end
    local restored, restore_error = restore_control()
    if not restored then return nil, restore_error end
    if response.status ~= "approved" then
      return fail("approval_denied", ac.text.present(response.note) and response.note or "approval request was denied")
    end

    self:progress({ step = "approval-granted", approval_id = approval_id })
    return {
      approved = true,
      approval_id = approval_id,
      note = ac.value.string(response.note),
    }
  end
  function ctx:deadline()
    return context.vars and context.vars.__ac_deadline or nil
  end
  function ctx:logger()
    return { log = function(_, message) ac.log(message) end }
  end
  function ctx:state()
    return self.state_table
  end
  return ctx
end

function ac.cancelled()
  return { __ac_status = "cancelled" }
end

local function handle_app_mode(app)
  if type(app) ~= "table" or getmetatable(app) ~= AppDefinition then
    return { ok = false, code = "invalid_app", error = "Lua app file must return a compute.app definition" }
  end
  local mode = context.vars and context.vars.__ac_app_mode or ""
  if mode == "schema" then
    return { ok = true, data = app_schema(app) }
  end
  if mode ~= "run" then
    return { ok = false, code = "invalid_app_mode", error = "unknown app mode: " .. tostring(mode) }
  end

  local function app_error_message(raw_error)
    if type(raw_error) == "table" then
      local mt = getmetatable(raw_error)
      if mt and mt.__tostring then
        return tostring(raw_error)
      end
      return tostring(raw_error.message or raw_error.error or raw_error.code or "operation failed")
    end
    local text = tostring(raw_error or "")
    text = text:gsub("\r\n", "\n")
    local stack_start = text:find("\nstack traceback:", 1, true)
    if stack_start then
      text = text:sub(1, stack_start - 1)
    end
    local line = text:match("([^\n]*)") or text
    while true do
      local stripped = line:match("^.-%.lua:%d+:%s*(.+)$") or line:match("^%[string.-%]:%d+:%s*(.+)$")
      if not stripped or stripped == line then
        break
      end
      line = stripped
    end
    line = line:gsub("^%s+", ""):gsub("%s+$", "")
    if line == "" then
      return "operation failed"
    end
    return line
  end

  local command_name = tostring(context.vars.__ac_app_command or "")
  local command = app.commands[command_name]
  if not command then
    return { ok = false, code = "unknown_command", error = "unknown command: " .. command_name }
  end
  local input = context.vars.__ac_app_input
  local input_schema = normalize_schema(command.input or {}, true)
  local input_ok, validated = validate_value(input_schema, input, "input", true)
  if not input_ok then
    return { ok = false, code = "invalid_input", error = validated }
  end

  input = validated
  local ctx = make_app_context(command_name, input)
  log_line("app", "start", {
    command = command_name,
    input = redacted(input),
  })
  ctx:trace("input", input)
  local started_at = __clock()
  local run_ok, result = xpcall(function()
    if context.restricted then
      return command.run({
        progress = function(_, value) ctx:progress(value) end,
        cancelled = function() return ctx:cancelled() end,
        request_approval = function(_, request) return ctx:request_approval(request) end,
      }, input)
    end
    return command.run(ctx, input)
  end, function(err) return err end)
  if not run_ok then
    local message = app_error_message(result)
    local failure_code = type(result) == "table" and tostring(result.code or "") or ""
    if failure_code == "" then failure_code = "operation_failed" end
    log_line("app", "failed", {
      command = command_name,
      elapsed_ms = math.floor((__clock() - started_at) * 1000),
      error = message,
    })
    return {
      ok = false,
      code = failure_code,
      error = message,
      data = { trace = trace, progress = ctx.progress_history, error = { message = message, raw = tostring(result) } },
    }
  end
  if type(result) == "table" and result.__ac_status == "cancelled" then
    log_line("app", "cancelled", {
      command = command_name,
      elapsed_ms = math.floor((__clock() - started_at) * 1000),
    })
    return {
      ok = false,
      code = "operation_cancelled",
      error = "operation cancelled",
      data = { trace = trace, progress = ctx.progress_history },
    }
  end

  local output_ok, output_err
  if type(result) == "table" and result.__ac_mcp_result == true then
    output_ok, output_err = validate_mcp_result(result, "result")
  else
    local output_schema = normalize_schema(command.output or {type="object",additionalProperties=true}, false)
    output_ok, output_err = validate_value(output_schema, result, "result", false)
  end
  if not output_ok then
    log_line("app", "invalid output", {
      command = command_name,
      elapsed_ms = math.floor((__clock() - started_at) * 1000),
      error = output_err,
    })
    return {
      ok = false,
      code = "invalid_output",
      error = output_err,
      data = { trace = trace, progress = ctx.progress_history },
    }
  end
  ctx:trace("result", result)
  log_line("app", "done", {
    command = command_name,
    elapsed_ms = math.floor((__clock() - started_at) * 1000),
    result = redacted(result),
  })
  return {
    ok = true,
    data = {
      result = result,
      trace = trace,
      progress = ctx.progress_history,
    }
  }
end

ac.app = {}
local function define_app(spec)
  spec = spec or {}
  if type(spec) ~= "table" then
    error("compute.app requires a table", 2)
  end
  if type(spec.name) ~= "string" or spec.name == "" then
    error("compute.app requires a non-empty name", 2)
  end
  local app = setmetatable({
    name = spec.name,
    title = spec.title or spec.name,
    version = spec.version or "",
    description = spec.description,
    commands = {},
    command_order = {},
  }, AppDefinition)
  assert(type(spec.commands) == "table", "compute.app requires commands")
  for name,command in pairs(spec.commands) do register(app, name, command) end
  table.sort(app.command_order)
  return app
end
function ac.app.active() return ac.request("app.active") end
function ac.app.launch(opts) return ac.request("app.launch", opts) end
function ac.app.activate_pid(pid) return ac.request("app.activate", { pid = tonumber(pid) or 0 }) end
function ac.app.activate(opts) return ac.request("app.activate",opts) end

ac.desktop = {}
function ac.desktop.session_state() return ac.request("desktop.status") end
function ac.desktop.wake(opts) return ac.request("desktop.wake", opts or {}) end

ac.window = {}
function ac.window.active() return ac.request("window.active") end
function ac.window.list(opts) return ac.request("window.list", opts or {}) end
function ac.window.activate(id) return ac.request("window.activate", { id = tostring(id or "") }) end
function ac.window.close(id, opts)
  opts = opts or {}
  if id ~= nil and id ~= "" then opts.id = id end
  return ac.request("window.close", opts)
end

runtime.normalize_schema = normalize_schema
runtime.validate_value = validate_value
runtime.handle_app_mode = handle_app_mode
runtime.define_app = define_app
