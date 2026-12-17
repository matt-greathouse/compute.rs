local runtime = ...
local json = runtime.json
local redacted = runtime.redacted
local log_line = runtime.log_line
local content_char_count = runtime.content_char_count
local trace = runtime.trace
local ac = runtime.ac
local validate_value = runtime.validate_value

local MicroAgent = {}
MicroAgent.__index = MicroAgent

local function parse_tool_call(call)
  local fn = call["function"] or {}
  local name = call.name or fn.name or ""
  local arguments = call.arguments or fn.arguments or {}
  if type(arguments) == "string" then
    if arguments == "" then
      arguments = {}
    else
      local ok, decoded = pcall(function() return json.decode(arguments) end)
      if not ok or type(decoded) ~= "table" then
        return nil, "tool call " .. tostring(name) .. " has invalid JSON arguments"
      end
      arguments = decoded
    end
  elseif type(arguments) ~= "table" then
    arguments = {}
  end
  return {
    id = call.id or call.tool_call_id or name,
    name = name,
    args = arguments,
    raw = call,
  }
end

local function normalize_tool_result(result)
  if result == nil then
    return ac.tool_result.ok({})
  end
  if type(result) == "table" and result.ok ~= nil then
    return result
  end
  return ac.tool_result.ok(result)
end

local function message_has_image_content(message)
  if type(message) ~= "table" or type(message.content) ~= "table" then
    return false
  end
  for _, item in ipairs(message.content) do
    if type(item) == "table" and (item.type == "image_path" or item.type == "image_url") then
      return true
    end
  end
  return false
end

local function trim_image_messages(messages, max_images)
  max_images = tonumber(max_images) or 3
  if max_images < 1 then max_images = 1 end
  local image_indexes = {}
  for i, message in ipairs(messages) do
    if message_has_image_content(message) then
      image_indexes[#image_indexes + 1] = i
    end
  end
  local remove_count = #image_indexes - max_images
  for i = 1, remove_count do
    messages[image_indexes[i]].__ac_drop_message = true
  end
  if remove_count > 0 then
    local kept = {}
    for _, message in ipairs(messages) do
      if not message.__ac_drop_message then
        kept[#kept + 1] = message
      end
      message.__ac_drop_message = nil
    end
    return kept
  end
  return messages
end

local function preserve_assistant_retry_message(message)
  if type(message) ~= "table" then
    return { role = "assistant", content = "" }
  end
  local preserved = {}
  for key, value in pairs(message) do
    preserved[key] = value
  end
  preserved.role = preserved.role or "assistant"
  if preserved.content == nil then
    preserved.content = ""
  end
  if type(preserved.tool_calls) == "table" and #preserved.tool_calls == 0 then
    preserved.tool_calls = nil
  end
  return preserved
end

function MicroAgent:dispatch_tool(ctx, opts, parsed)
  local tool = self.tool_map[parsed.name]
  if not tool then
    return ac.tool_result.error({ code = "unknown_tool", message = "unknown tool: " .. tostring(parsed.name) })
  end
  local ok, validated = validate_value(tool.input, parsed.args, "tool." .. parsed.name, true)
  if not ok then
    return ac.tool_result.error({ code = "invalid_input", message = validated })
  end
  parsed.args = validated
  local callbacks = opts.on_tool_call or {}
  local callback = callbacks[parsed.name]
  local call = { id = parsed.id, name = parsed.name, args = parsed.args, raw = parsed.raw }
  if callback then
    local callback_ok, callback_result = xpcall(function() return callback(call) end, tostring)
    if not callback_ok then
      return ac.tool_result.error({ code = "tool_error", message = tostring(callback_result) })
    end
    return normalize_tool_result(callback_result)
  end
  if tool.handler then
    local handler_ok, handler_result = xpcall(function() return tool.handler(ctx, parsed.args, call) end, tostring)
    if not handler_ok then
      return ac.tool_result.error({ code = "tool_error", message = tostring(handler_result) })
    end
    return normalize_tool_result(handler_result)
  end
  return ac.tool_result.error({ code = "tool_error", message = "tool has no handler: " .. tostring(parsed.name) })
end

function MicroAgent:run_loop(ctx, opts)
  opts = opts or {}
  local messages = {}
  if self.system and self.system ~= "" then
    messages[#messages + 1] = { role = "system", content = self.system }
  end
  local user_content = opts.user_content
  if user_content == nil then
    user_content = json.encode({
      goal = opts.goal or "",
      state = opts.state or {},
    })
  end
  messages[#messages + 1] = {
    role = "user",
    content = user_content,
  }

  local model_tools = {}
  for _, tool in ipairs(self.tools) do
    model_tools[#model_tools + 1] = tool.model_tool
  end

  local max_steps = tonumber(opts.max_steps) or tonumber(self.spec.max_steps) or 10
  local max_runtime_ms = tonumber(opts.max_runtime_ms)
    or tonumber(opts.max_runtime_ms)
    or tonumber(self.spec.max_runtime_ms)
    or tonumber(self.spec.max_runtime_ms)
  if max_runtime_ms ~= nil and max_runtime_ms <= 0 then
    return { ok = false, error = { code = "invalid_input", message = "micro-agent max_runtime_ms must be positive" } }
  end
  local runtime_started_ms = ac.monotonic_ms(max_runtime_ms ~= nil)
  local function runtime_remaining()
    if max_runtime_ms == nil then return nil end
    local paused_ms = tonumber(ctx and ctx._ac_paused_ms) or 0
    return max_runtime_ms - (ac.monotonic_ms() - runtime_started_ms - paused_ms)
  end
  local function stopped(step)
    if ctx.cancelled and ctx:cancelled() then
      log_line("agent", "cancelled", { name = self.name, step = step })
      return { ok = false, error = { code = "operation_cancelled", message = "operation cancelled" } }
    end
    local remaining = runtime_remaining()
    if remaining ~= nil and remaining <= 0 then
      log_line("agent", "runtime timeout", { name = self.name, max_runtime_ms = max_runtime_ms })
      return { ok = false, error = { code = "runtime_timeout", message = "micro-agent exceeded max_runtime_ms" } }
    end
  end
  local max_missing_tool_replies = tonumber(opts.max_missing_tool_replies)
    or tonumber(self.spec.max_missing_tool_replies)
    or 2
  local missing_tool_replies = 0
  local tool_names = {}
  for _, tool in ipairs(self.tools) do
    tool_names[#tool_names + 1] = tool.name
  end
  table.sort(tool_names)
  log_line("agent", "start", {
    name = self.name,
    model = opts.model or self.spec.model,
    max_steps = max_steps,
    tools = #model_tools,
    goal = opts.goal or "",
  })
  for step = 1, max_steps do
    local stop = stopped(step)
    if stop then return stop end
    local request = {
      model = opts.model or self.spec.model,
      temperature = self.spec.temperature or 0,
      max_tokens = self.spec.max_tokens or 1200,
      messages = messages,
      tools = model_tools,
      tool_choice = opts.tool_choice or self.spec.tool_choice or "auto",
    }
    local remaining = runtime_remaining()
    if remaining ~= nil then
      request.timeout_ms = math.max(1, math.floor(math.min(tonumber(request.timeout_ms) or remaining, remaining)))
    end
    if opts.chat_template_kwargs ~= nil then
      request.chat_template_kwargs = opts.chat_template_kwargs
    elseif self.spec.chat_template_kwargs ~= nil then
      request.chat_template_kwargs = self.spec.chat_template_kwargs
    end
    log_line("agent", "model step", {
      name = self.name,
      step = step,
      messages = #messages,
      tools = #model_tools,
      model = request.model,
      temperature = request.temperature,
      max_tokens = request.max_tokens,
    })
    if ctx.trace then ctx:trace("model_request", { step = step, tools = model_tools }) end
    local chat = ac.llm.chat(request)
    stop = stopped(step)
    if stop then return stop end
    local message = chat.message or chat
    if ctx.trace then ctx:trace("model_response", message) end
    local tool_calls = message.tool_calls or chat.tool_calls
    log_line("agent", "model reply", {
      name = self.name,
      step = step,
      content_chars = content_char_count(message),
      tool_calls = type(tool_calls) == "table" and #tool_calls or 0,
    })
    if type(tool_calls) ~= "table" or #tool_calls == 0 then
      missing_tool_replies = missing_tool_replies + 1
      log_line("agent", "missing tool call", { name = self.name, step = step })
      if missing_tool_replies <= max_missing_tool_replies and step < max_steps then
        messages[#messages + 1] = preserve_assistant_retry_message(message)
        messages[#messages + 1] = {
          role = "user",
          content = "Your previous response did not call a tool. Continue by calling exactly one available tool and do not answer in prose. Available tools: " .. table.concat(tool_names, ", "),
        }
        if ctx.trace then
          ctx:trace("missing_tool_retry", { step = step, tools = tool_names })
        end
        goto continue_agent_loop
      end
      return { ok = false, error = { code = "missing_tool_call", message = "micro-agent model response did not contain a tool call" } }
    end
    missing_tool_replies = 0
    messages[#messages + 1] = message

    for _, raw_call in ipairs(tool_calls) do
      stop = stopped(step)
      if stop then return stop end
      local parsed, parse_error = parse_tool_call(raw_call)
      if not parsed then
        log_line("tool", "parse failed", { step = step, error = parse_error })
        return { ok = false, error = { code = "invalid_input", message = parse_error } }
      end
      log_line("tool", "call", {
        step = step,
        id = parsed.id,
        name = parsed.name,
        args = redacted(parsed.args),
      })
      local result = self:dispatch_tool(ctx, opts, parsed)
      log_line("tool", result.ok and "ok" or "failed", {
        step = step,
        id = parsed.id,
        name = parsed.name,
        done = result.done,
        code = result.error and result.error.code or nil,
        message = result.error and result.error.message or nil,
        result = result.result and redacted(result.result) or nil,
      })
      if ctx.trace then
        ctx:trace("tool_call", { tool = parsed.name, args = parsed.args, result = result })
      end
      messages[#messages + 1] = {
        role = "tool",
        tool_call_id = parsed.id,
        content = json.encode(result),
      }
      local image_path = result
        and type(result.result) == "table"
        and result.result.__ac_image_path
        or nil
      if type(image_path) == "string" and image_path ~= "" then
        log_line("agent", "image", { step = step, path = image_path })
        messages[#messages + 1] = {
          role = "user",
          content = {
            { type = "text", text = "Screenshot captured. Inspect this image before choosing the next tool call." },
            { type = "image_path", path = image_path },
          },
        }
        messages = trim_image_messages(messages, opts.max_images or self.spec.max_images or 3)
      end
      if result.done then
        log_line("agent", "done", { name = self.name, step = step, result = redacted(result.result or {}) })
        return { ok = true, result = result.result or {} }
      end
      if not result.ok then
        log_line("agent", "failed", { name = self.name, step = step, error = result.error or { code = "tool_error" } })
        return { ok = false, error = result.error or { code = "tool_error", message = "tool failed" } }
      end
    end
    ::continue_agent_loop::
  end
  log_line("agent", "timeout", { name = self.name, max_steps = max_steps })
  return { ok = false, error = { code = "timeout", message = "micro-agent exceeded max_steps" } }
end

ac.micro_agent = {}
function ac.micro_agent.define(spec)
  spec = spec or {}
  local tools = spec.tools or {}
  local tool_map = {}
  for _, tool in ipairs(tools) do
    if type(tool) ~= "table" or not tool.__ac_tool then
      error("ac.micro_agent.define tools must come from ac.tool.define or ac.tools.*", 2)
    end
    tool_map[tool.name] = tool
  end
  return setmetatable({
    name = spec.name or "",
    system = spec.system or "",
    spec = spec,
    tools = tools,
    tool_map = tool_map,
  }, MicroAgent)
end

function ac.micro_agent.user_content(data, screenshot)
  local content = {
    { type = "text", text = json.encode(data or {}) },
  }
  local image_path = nil
  if type(screenshot) == "string" then
    image_path = screenshot
  elseif type(screenshot) == "table" then
    image_path = screenshot.__ac_image_path or screenshot.path or screenshot.image
  end
  if type(image_path) == "string" and image_path ~= "" then
    content[#content + 1] = { type = "image_path", path = image_path }
  end
  return content
end

function ac.micro_agent.run(ctx, spec)
  spec = spec or {}
  local result = ac.micro_agent.define({
    name = spec.name,
    system = spec.prompt or spec.system,
    model = spec.model or ac.models.main_fabric(),
    max_tokens = spec.max_tokens or 2400,
    max_steps = spec.max_steps or 12,
    max_images = spec.max_images or 3,
    temperature = spec.temperature or 0,
    tool_choice = spec.tool_choice,
    chat_template_kwargs = spec.chat_template_kwargs or { enable_thinking = false },
    tools = spec.tools or {},
  }):run_loop(ctx, {
    goal = spec.goal,
    state = spec.state,
    user_content = spec.user_content,
    max_steps = spec.max_steps,
    max_runtime_ms = spec.max_runtime_ms,
    tool_choice = spec.tool_choice,
    on_tool_call = spec.on_tool_call,
  })
  if result.ok then
    return result.result or {}
  end

  local err = result.error or {}
  error(setmetatable({
    code = tostring(err.code or "operation_failed"),
    message = tostring(err.message or err.code or "micro-agent failed"),
    details = err.details,
  }, {
    __tostring = function(value) return value.message end,
  }), 0)
end
