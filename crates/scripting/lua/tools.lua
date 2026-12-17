local runtime = ...
local json = runtime.json
local context = runtime.context
local merge = runtime.merge
local option_value = runtime.option_value
local ac = runtime.ac
local normalize_schema = runtime.normalize_schema
local response_data = runtime.response_data
local focus_app_name = runtime.focus_app_name

local Agent = {}
Agent.__index = Agent

function Agent:system(text)
  self.system_prompt = tostring(text or "")
  return self
end

function Agent:tool(name, spec)
  self.tools[name] = spec or {}
  return self
end

function Agent:run(input)
  if self.run_fn then
    return self.run_fn(input or {}, self)
  end
  local messages = {}
  if self.system_prompt and self.system_prompt ~= "" then
    messages[#messages + 1] = { role = "system", content = self.system_prompt }
  elseif self.spec and self.spec.purpose then
    messages[#messages + 1] = { role = "system", content = tostring(self.spec.purpose) }
  end
  messages[#messages + 1] = {
    role = "user",
    content = {
      { type = "text", text = json.encode(input or {}) },
    },
  }
  return ac.llm.chat({
    model = self.spec and self.spec.model or nil,
    temperature = self.spec and self.spec.temperature or 0,
    max_tokens = self.spec and self.spec.max_tokens or 1200,
    messages = messages,
  })
end

ac.agent = {}
function ac.agent.define(name, spec)
  local agent = setmetatable({
    name = name,
    spec = spec or {},
    tools = {},
    system_prompt = "",
    run_fn = spec and spec.run or nil,
  }, Agent)
  return agent
end

ac.tool_result = {}
function ac.tool_result.ok(result)
  return { ok = true, result = result or {} }
end
function ac.tool_result.done(result)
  return { ok = true, done = true, result = result or {} }
end
function ac.tool_result.error(error_value)
  error_value = error_value or {}
  return {
    ok = false,
    error = {
      code = error_value.code or "tool_error",
      message = error_value.message or "tool failed",
      details = error_value.details,
    },
  }
end
function ac.tool_result.invalid(message, code)
  return ac.tool_result.error({ code = code or "invalid_input", message = message or "invalid input" })
end

ac.mcp = {}
function ac.mcp.result(spec)
  spec = spec or {}
  return {
    __ac_mcp_result = true,
    text = tostring(spec.text or ""),
    structured = spec.structured or {},
    images = spec.images or {},
  }
end

ac.tool = {}
function ac.tool.define(name, spec)
  if type(name) ~= "string" or name == "" then
    error("ac.tool.define requires a non-empty name", 2)
  end
  spec = spec or {}
  local input_schema = normalize_schema(spec.input or {}, true)
  return {
    __ac_tool = true,
    name = name,
    description = spec.description or "",
    input = input_schema,
    handler = spec.handler,
    model_tool = {
      type = "function",
      ["function"] = {
        name = name,
        description = spec.description or "",
        parameters = input_schema,
      },
    },
  }
end
function ac.tool.inputless(name, description, handler)
  return ac.tool.define(name, {
    description = description or "",
    input = {
      type = "object",
      properties = {},
      additionalProperties = false,
    },
    handler = handler,
  })
end

local function standard_tool(name, spec, handler)
  spec = spec or {}
  spec.handler = handler
  local tool = ac.tool.define(name, spec)
  tool.standard = true
  return tool
end

ac.tools = {}
local function screenshot_tool_input(spec, extra)
  spec = spec or {}
  local properties = {
    max_dimension = {
      type = "integer",
      default = option_value(spec, "max_dimension", nil, 1200),
      minimum = 1,
      maximum = 1600,
    },
    frontmost_window_only = {
      type = "boolean",
      default = option_value(spec, "frontmost_window_only", nil, false),
    },
  }
  for name, value in pairs(extra or {}) do properties[name] = value end
  return properties
end

local function capture_tool_screenshot(ctx, spec, args)
  local focus_app = focus_app_name(nil, spec)
  local store = spec.store
  local default_max_dimension = option_value(spec, "max_dimension", nil, 1200)
  local default_frontmost_window_only = option_value(spec, "frontmost_window_only", nil, false)
  local params = {
    max_dimension = args.max_dimension or default_max_dimension,
    frontmost_window_only = args.frontmost_window_only,
  }
  if params.frontmost_window_only == nil then params.frontmost_window_only = default_frontmost_window_only end
  if type(focus_app) == "string" and focus_app ~= "" then
    return ac.desktop.screenshot_for_app(focus_app, store, merge(params, {
      focus_timeout_ms = option_value(spec, "focus_timeout_ms", nil, 10000),
      focus_poll_ms = option_value(spec, "focus_poll_ms", nil, 200),
      focus_allow_error = option_value(spec, "focus_allow_error", nil, false),
    }))
  end
  local result = ctx and ctx.screenshot and ctx:screenshot(params) or ac.screenshot(nil, params)
  return ac.desktop.remember_screenshot(store, response_data(result))
end

function ac.tools.screenshot(spec)
  spec = spec or {}
  return standard_tool("screenshot", {
    description = "Capture a bounded screenshot for visual desktop state. The output path is generated by compute.",
    input = screenshot_tool_input(spec),
  }, function(ctx, args)
    return ac.tool_result.ok(capture_tool_screenshot(ctx, spec, args))
  end)
end

local function action_tool_result(spec, store, action)
  if option_value(spec, "observe_after_action", nil, false) ~= true then
    return ac.tool_result.ok(action or {})
  end
  ac.request("desktop.wait", {
    stable_screen_ms = option_value(spec, "stable_ms", nil, 300),
    timeout_ms = option_value(spec, "stable_timeout_ms", nil, 5000),
  }, { allow_error = true })
  local screenshot = ac.desktop.capture_required_screenshot(nil, store, {
    max_dimension = option_value(spec, "max_dimension", nil, 1200),
    frontmost_window_only = option_value(spec, "frontmost_window_only", nil, false),
  })
  return ac.tool_result.ok({
    action = action or {},
    screenshot = screenshot,
    image = screenshot.__ac_image_path,
    __ac_image_path = screenshot.__ac_image_path,
  })
end

local function rect_tool_schema(extra)
  local properties = {
    rect = ac.schemas.rect_like(),
  }
  for name, value in pairs(extra or {}) do properties[name] = value end
  return {
    type = "object",
    properties = properties,
    required = { "rect" },
    additionalProperties = false,
  }
end

local function pointer_tool_options(spec, store, extra)
  return merge({
    store = store,
    coordinate_space = option_value(spec, "coordinate_space", nil, nil),
    require_screenshot = option_value(spec, "require_screenshot", nil, false),
    focus_app = focus_app_name(nil, spec),
    focus_timeout_ms = option_value(spec, "focus_timeout_ms", nil, 10000),
    focus_poll_ms = option_value(spec, "focus_poll_ms", nil, 200),
    focus_allow_error = option_value(spec, "focus_allow_error", nil, false),
  }, extra or {})
end

local function rect_center_target(store, rect, opts)
  local screen, err = ac.desktop.rect_to_screen(store, rect, nil, opts)
  if not screen then return nil, err end
  return "point:" .. tostring(math.floor((screen.left + screen.right) / 2))
    .. "," .. tostring(math.floor((screen.top + screen.bottom) / 2))
end

function ac.tools.click_box(spec)
  spec = spec or {}
  local store = spec.store
  return standard_tool("click_box", {
    description = "Click the center of a visible rectangle. Requires rect, never x/y points. Supports left, right, or middle clicks and click counts from 1 to 5.",
    input = rect_tool_schema({
      button = { type = "string", default = "left", enum = { "left", "right", "middle" } },
      click_count = { type = "integer", default = 1, minimum = 1, maximum = 5 },
      humanize = { type = "boolean" },
      jitter = { type = "number", minimum = 0, maximum = 0.6 },
    }),
  }, function(_, args)
    local result, err = ac.desktop.click_rect(ac.rect.normalize(args.rect), pointer_tool_options(spec, store, {
      normalized = args.normalized,
      humanize = args.humanize,
      jitter = args.jitter,
      button = args.button or "left",
      click_count = args.click_count or 1,
      rect_click_x_fraction = 0.5,
      rect_click_y_fraction = 0.5,
    }))
    if not result then
      return ac.tool_result.error({ code = "invalid_input", message = "click_box " .. tostring(err) })
    end
    return action_tool_result(spec, store, result)
  end)
end

function ac.tools.drag_box(spec)
  spec = spec or {}
  local store = spec.store
  return standard_tool("drag_box", {
    description = "Drag from the center of one visible rectangle to the center of another.",
    input = {
      type = "object",
      properties = {
        from_rect = ac.schemas.rect_like(),
        to_rect = ac.schemas.rect_like(),
        button = { type = "string", default = "left", enum = { "left", "right", "middle" } },
        duration_ms = { type = "integer", minimum = 0, maximum = 5000 },
        steps = { type = "integer", minimum = 0, maximum = 120 },
        humanize = { type = "boolean" },
        jitter = { type = "number", minimum = 0, maximum = 0.6 },
      },
      required = { "from_rect", "to_rect" },
      additionalProperties = false,
    },
  }, function(_, args)
    local opts = pointer_tool_options(spec, store)
    local from, err = rect_center_target(store, ac.rect.normalize(args.from_rect), opts)
    if not from then return ac.tool_result.error({ code = "invalid_input", message = "drag_box " .. tostring(err) }) end
    local to, to_err = rect_center_target(store, ac.rect.normalize(args.to_rect), opts)
    if not to then return ac.tool_result.error({ code = "invalid_input", message = "drag_box " .. tostring(to_err) }) end
    local params = {
      from = from,
      to = to,
      button = args.button or "left",
      duration_ms = args.duration_ms,
      steps = args.steps,
      humanize = args.humanize,
      jitter = args.jitter,
    }
    local focus_app = focus_app_name(nil, spec)
    local result = focus_app
      and ac.desktop.step_for_app(focus_app, "drag", "mouse.drag", params, spec)
      or response_data(ac.request("mouse.drag", params))
    return action_tool_result(spec, store, result)
  end)
end

local function scroll_tool(name, spec, fixed_direction)
  spec = spec or {}
  local store = spec.store
  local focus_app = focus_app_name(nil, spec)
  local properties = {
    pixels = { type = "integer", default = 600, minimum = 1, maximum = 3000 },
    humanize = { type = "boolean" },
    jitter = { type = "number", minimum = 0, maximum = 0.6 },
  }
  local required = nil
  if fixed_direction == nil then
    properties.direction = { type = "string", enum = { "up", "down", "left", "right" } }
    properties.anchor_rect = ac.schemas.rect_like()
    required = { "direction" }
  end
  return standard_tool(name, {
    description = fixed_direction
      and ("Scroll " .. fixed_direction .. " by a bounded amount")
      or "Scroll in one direction by a bounded amount, optionally anchored inside a visible rectangle.",
    input = {
      type = "object",
      properties = properties,
      required = required,
      additionalProperties = false,
    },
  }, function(_, args)
    local direction = fixed_direction or args.direction
    local pixels = tonumber(args.pixels) or 600
    local vectors = {
      up = { dy = pixels, dx = 0 },
      down = { dy = -pixels, dx = 0 },
      left = { dy = 0, dx = pixels },
      right = { dy = 0, dx = -pixels },
    }
    local params = vectors[direction]
    params.humanize, params.jitter = args.humanize, args.jitter
    if args.anchor_rect ~= nil then
      local screen_rect, err = ac.desktop.rect_to_screen(store, ac.rect.normalize(args.anchor_rect), nil, {
        coordinate_space = option_value(spec, "coordinate_space", nil, nil),
        require_screenshot = option_value(spec, "require_screenshot", nil, false),
      })
      if not screen_rect then
        return ac.tool_result.error({ code = "invalid_input", message = name .. " " .. tostring(err) })
      end
      params.at = "point:" .. tostring(math.floor((screen_rect.left + screen_rect.right) / 2))
        .. "," .. tostring(math.floor((screen_rect.top + screen_rect.bottom) / 2))
    end
    local result = focus_app
      and ac.desktop.step_for_app(focus_app, "mouse.scroll", "mouse.scroll", params, spec)
      or response_data(ac.request("mouse.scroll", params))
    local action = { amount = pixels, result = result }
    if fixed_direction == nil then action.direction = direction end
    return action_tool_result(spec, store, action)
  end)
end

function ac.tools.scroll(spec)
  return scroll_tool("scroll", spec, nil)
end
function ac.tools.scroll_down(spec)
  return scroll_tool("scroll_down", spec, "down")
end
function ac.tools.scroll_up(spec)
  return scroll_tool("scroll_up", spec, "up")
end
function ac.tools.press_key(spec)
  spec = spec or {}
  local focus_app = focus_app_name(nil, spec)
  local store = spec.store
  return standard_tool("press_key", {
    description = "Press a key or key chord",
    input = {
      keys = { type = "string", required = true },
      hold_ms = { type = "integer", minimum = 1, maximum = 5000 },
      humanize = { type = "boolean" },
      jitter = { type = "number", minimum = 0, maximum = 0.6 },
    },
  }, function(_, args)
    local params = { keys = args.keys, hold_ms = args.hold_ms, humanize = args.humanize, jitter = args.jitter }
    local result = focus_app and ac.desktop.step_for_app(focus_app, "keyboard.press", "keyboard.press", params, spec) or response_data(ac.request("keyboard.press", params))
    return action_tool_result(spec, store, result)
  end)
end
function ac.tools.type_text(spec)
  spec = spec or {}
  local focus_app = focus_app_name(nil, spec)
  local store = spec.store
  return standard_tool("type_text", {
    description = "Type text into the focused field",
    input = {
      text = { type = "string", required = true },
      paste = { type = "boolean", default = false },
      hold_ms = { type = "integer", minimum = 0, maximum = 5000 },
      humanize = { type = "boolean" },
      jitter = { type = "number", minimum = 0, maximum = 0.6 },
    },
  }, function(_, args)
    local params = { text = args.text, paste = args.paste == true, hold_ms = args.hold_ms,
      humanize = args.humanize, jitter = args.jitter }
    local result = focus_app and ac.desktop.step_for_app(focus_app, "keyboard.type", "keyboard.type", params, spec) or response_data(ac.request("keyboard.type", params))
    return action_tool_result(spec, store, result)
  end)
end

local function interactive_snapshot(spec)
  local snapshot = ac.request("screen.snapshot", {
    interactive_only = true,
    max_depth = option_value(spec, "snapshot_max_depth", nil, 8),
    max_nodes = option_value(spec, "snapshot_max_nodes", nil, 250),
  }, { allow_error = true })
  if snapshot and snapshot.ok then return snapshot.data or {} end
  return {
    available = false,
    code = snapshot and snapshot.error and snapshot.error.code or "snapshot_unavailable",
    error = snapshot and snapshot.error and snapshot.error.message or "accessibility snapshot unavailable",
  }
end

function ac.tools.observe_desktop(spec)
  spec = spec or {}
  return standard_tool("observe_desktop", {
    description = "Observe the desktop with a screenshot, frontmost application, active window, and optional bounded interactive accessibility snapshot.",
    input = screenshot_tool_input(spec, {
      include_accessibility = {
        type = "boolean",
        default = option_value(spec, "include_accessibility", nil, false),
      },
    }),
  }, function(ctx, args)
    local active = response_data(ac.request("app.active", {}, { allow_error = true })) or {}
    local window = response_data(ac.request("window.active", {}, { allow_error = true })) or {}
    local screenshot = capture_tool_screenshot(ctx, spec, args)
    local result = {
      app = active.app or active,
      window = window.window or window,
      screenshot = screenshot,
      image = screenshot.__ac_image_path,
      __ac_image_path = screenshot.__ac_image_path,
      coordinate = ac.desktop.screenshot_state(screenshot, {
        coordinate_space = option_value(spec, "coordinate_space", nil, "model_1000"),
      }),
    }
    if args.include_accessibility == true then
      result.accessibility = interactive_snapshot(spec)
    end
    return ac.tool_result.ok(result)
  end)
end

function ac.tools.activate_app(spec)
  spec = spec or {}
  local store = spec.store
  return standard_tool("activate_app", {
    description = "Launch or activate an application by name, bundle id, or path, then observe the result. If name lookup fails, retry with a bundle id or path.",
    input = {
      app = { type = "string", required = true },
    },
  }, function(_, args)
    local focused = ac.desktop.focus_app(args.app, {
      timeout_ms = option_value(spec, "focus_timeout_ms", nil, 10000),
      poll_ms = option_value(spec, "focus_poll_ms", nil, 200),
      allow_error = true,
    })
    for _, step in ipairs(focused.data and focused.data.results or {}) do
      if step.ok ~= true then
        return ac.tool_result.error({
          code = step.error and step.error.code or "app_launch_failed",
          message = step.error and step.error.message or
            ("could not launch or activate " .. tostring(args.app)),
        })
      end
    end
    local result = action_tool_result(spec, store, {
      app = args.app,
      focused = response_data(focused),
    })
    if result.ok and option_value(spec, "include_accessibility", nil, false) == true then
      result.result.accessibility = interactive_snapshot(spec)
    end
    return result
  end)
end

function ac.tools.list_windows()
  return standard_tool("list_windows", {
    description = "List visible application windows, optionally restricted to one application.",
    input = {
      app = { type = "string" },
    },
  }, function(_, args)
    local params = {}
    if ac.text.present(args.app) then params.app = args.app end
    local response = ac.request("window.list", params, { allow_error = true })
    if not response.ok then
      return ac.tool_result.error({
        code = response.error and response.error.code or "window_list_failed",
        message = response.error and response.error.message or "could not list windows",
      })
    end
    return ac.tool_result.ok(response_data(response))
  end)
end

function ac.tools.activate_window(spec)
  spec = spec or {}
  local store = spec.store
  return standard_tool("activate_window", {
    description = "Activate an exact window id returned by list_windows, then observe it.",
    input = {
      id = { type = "string", required = true },
    },
  }, function(_, args)
    local activated = response_data(ac.request("window.activate", { id = args.id }))
    return action_tool_result(spec, store, activated)
  end)
end

function ac.tools.request_approval(spec)
  spec = spec or {}
  return standard_tool("request_approval", {
    description = "Pause an asynchronous operation and request explicit approval before a consequential action.",
    input = {
      title = { type = "string", required = true },
      reason = { type = "string", required = true },
      action = { type = "string", required = true },
      risk = {
        type = "string",
        default = "other",
        enum = { "communication", "destructive", "external_side_effect", "financial", "security", "other" },
      },
      details = { type = "object", properties = {}, additionalProperties = true },
      timeout_ms = {
        type = "integer",
        default = option_value(spec, "approval_timeout_ms", nil, 600000),
        minimum = 1000,
        maximum = 3600000,
      },
    },
  }, function(ctx, args)
    if not ctx or type(ctx.request_approval) ~= "function" then
      return ac.tool_result.error({
        code = "approval_unavailable",
        message = "the current app context does not support approval requests",
      })
    end
    local approved, err = ctx:request_approval(args)
    if not approved then return ac.tool_result.error(err) end
    return ac.tool_result.ok(approved)
  end)
end

function ac.tools.click_target(spec)
  spec = spec or {}
  local store = spec.store
  return standard_tool("click_target", {
    description = "Click an exact accessibility target such as @ref from the latest observe_desktop snapshot. Prefer this over click_box when a matching ref exists.",
    input = {
      target = { type = "string", required = true },
      button = { type = "string", default = "left", enum = { "left", "right", "middle" } },
      click_count = { type = "integer", default = 1, minimum = 1, maximum = 5 },
    },
  }, function(_, args)
    local clicked = response_data(ac.request("mouse.click", {
      target = args.target,
      button = args.button or "left",
      click_count = args.click_count or 1,
    }))
    return action_tool_result(spec, store, clicked)
  end)
end

function ac.tools.action_sequence(spec)
  spec = spec or {}
  local store = spec.store
  return standard_tool("action_sequence", {
    description = "Run 1-12 deterministic native clicks, key presses, or text inputs in order, stopping on the first failure, then observe once. Use only when no intermediate screenshot is needed.",
    input = {
      type = "object",
      properties = {
        actions = {
          type = "array",
          minItems = 1,
          maxItems = 12,
          items = {
            type = "object",
            properties = {
              kind = { type = "string", enum = { "click_target", "press_key", "type_text" } },
              target = { type = "string" },
              button = { type = "string", enum = { "left", "right", "middle" } },
              click_count = { type = "integer", minimum = 1, maximum = 5 },
              keys = { type = "string" },
              hold_ms = { type = "integer", minimum = 1, maximum = 5000 },
              text = { type = "string" },
              paste = { type = "boolean" },
            },
            required = { "kind" },
            additionalProperties = false,
          },
        },
      },
      required = { "actions" },
      additionalProperties = false,
    },
  }, function(_, args)
    local actions = args.actions or {}
    if #actions < 1 or #actions > 12 then
      return ac.tool_result.invalid("action_sequence requires 1-12 actions")
    end
    local steps = {}
    for index, action in ipairs(actions) do
      local kind = action.kind
      local params
      if kind == "click_target" and ac.text.present(action.target) then
        params = {
          target = action.target,
          button = action.button or "left",
          click_count = action.click_count or 1,
        }
      elseif kind == "press_key" and ac.text.present(action.keys) then
        params = { keys = action.keys, hold_ms = action.hold_ms }
      elseif kind == "type_text" and type(action.text) == "string" then
        params = { text = action.text, paste = action.paste == true }
      else
        return ac.tool_result.invalid("action_sequence action " .. tostring(index) .. " is missing fields for " .. tostring(kind))
      end
      steps[#steps + 1] = {
        id = "action-" .. tostring(index),
        method = kind == "click_target" and "mouse.click" or (kind == "press_key" and "keyboard.press" or "keyboard.type"),
        params = params,
      }
    end
    local sequence = ac.batch(steps, { allow_error = true })
    return action_tool_result(spec, store, { sequence = response_data(sequence) })
  end)
end

function ac.tools.desktop_agent(opts)
  opts = opts or {}
  local store = opts.store or {}
  local action_opts = merge(opts, {
    store = store,
    coordinate_space = option_value(opts, "coordinate_space", nil, "model_1000"),
    require_screenshot = true,
    observe_after_action = true,
  })
  return {
    ac.tools.observe_desktop(merge(opts, { store = store })),
    ac.tools.activate_app(action_opts),
    ac.tools.list_windows(),
    ac.tools.activate_window(action_opts),
    ac.tools.click_box(action_opts),
    ac.tools.drag_box(action_opts),
    ac.tools.scroll(action_opts),
    ac.tools.press_key(action_opts),
    ac.tools.type_text(action_opts),
    ac.tools.wait_stable(),
    ac.tools.request_approval(opts),
    ac.tools.click_target(action_opts),
    ac.tools.action_sequence(action_opts),
    ac.tools.done(),
    ac.tools.blocked(),
  }
end

function ac.tools.desktop_app(app, opts)
  opts = opts or {}
  local store = opts.store or {}
  local focus_opts = {
    focus_app = app,
    focus_timeout_ms = option_value(opts, "focus_timeout_ms", nil, 10000),
    focus_poll_ms = option_value(opts, "focus_poll_ms", nil, 200),
    focus_allow_error = option_value(opts, "focus_allow_error", nil, false),
  }
  return {
    ac.tools.screenshot({
      focus_app = app,
      store = store,
      frontmost_window_only = option_value(opts, "frontmost_window_only", nil, false),
      max_dimension = option_value(opts, "max_dimension", nil, 1200),
      focus_timeout_ms = focus_opts.focus_timeout_ms,
      focus_poll_ms = focus_opts.focus_poll_ms,
      focus_allow_error = focus_opts.focus_allow_error,
    }),
    ac.tools.click_box({
      focus_app = app,
      store = store,
      require_screenshot = option_value(opts, "require_screenshot", nil, false),
      coordinate_space = option_value(opts, "coordinate_space", nil, nil),
      focus_timeout_ms = focus_opts.focus_timeout_ms,
      focus_poll_ms = focus_opts.focus_poll_ms,
      focus_allow_error = focus_opts.focus_allow_error,
    }),
    ac.tools.scroll_down(focus_opts),
    ac.tools.scroll_up(focus_opts),
    ac.tools.press_key(focus_opts),
    ac.tools.type_text(focus_opts),
  }
end
function ac.tools.wait()
  return standard_tool("wait", {
    description = "Wait for a desktop condition",
    input = {
      frontmost = { type = "string" },
      timeout_ms = { type = "integer", minimum = 1, maximum = 120000 },
      poll_ms = { type = "integer", minimum = 50, maximum = 5000 },
    },
  }, function(_, args)
    local result = ac.wait(args)
    return ac.tool_result.ok(result.data or result)
  end)
end
function ac.tools.wait_stable()
  return standard_tool("wait_stable", {
    description = "Wait for the screen to become stable",
    input = {
      stable_ms = { type = "integer", default = 750, minimum = 0, maximum = 10000 },
      timeout_ms = { type = "integer", default = 5000, minimum = 1, maximum = 120000 },
    },
  }, function(_, args)
    local result = ac.wait_stable_screen(args.stable_ms or 750, { timeout_ms = args.timeout_ms or 5000 })
    return ac.tool_result.ok({ stable_ms = args.stable_ms or 750, result = result.data or result })
  end)
end
function ac.tools.done()
  return standard_tool("done", {
    description = "Mark the micro-agent task complete",
    input = {
      reason = { type = "string" },
    },
  }, function(_, args)
    return { ok = true, done = true, result = { reason = args.reason or "done" } }
  end)
end
function ac.tools.blocked()
  return standard_tool("blocked", {
    description = "Report that the screen or task is blocked",
    input = {
      reason = { type = "string" },
      code = { type = "string" },
    },
  }, function(_, args)
    return ac.tool_result.error({
      code = args.code or "screen_blocked",
      message = args.reason or "The screen is blocked",
    })
  end)
end
