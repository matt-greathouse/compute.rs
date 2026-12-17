local runtime = ...
local context = runtime.context
local merge = runtime.merge
local option_value = runtime.option_value
local ac = runtime.ac

function ac.wait(opts, request_opts) return ac.request("desktop.wait", opts or {}, request_opts or {}) end
function ac.wait_frontmost(app, opts) return ac.wait(merge({ frontmost = app }, opts)) end
function ac.wait_stable_screen(ms, opts) return ac.wait(merge({ stable_screen_ms = ms }, opts)) end
function ac.sleep(ms)
  ms = math.max(1, math.floor(tonumber(ms) or 1))
  return ac.wait({ delay_ms = ms, timeout_ms = ms })
end

function ac.snapshot(opts) return ac.request("screen.snapshot", opts or {}) end
function ac.screenshot(path, opts)
  local params = merge(opts or {}, path and { path = path } or {})
  return ac.request("screen.capture", params)
end
function ac.screenshot_region(path, x, y, width, height, opts)
  return ac.screenshot(path, merge({ x = x, y = y, width = width, height = height }, opts or {}))
end

local function response_data(response)
  return ac.response.data(response)
end

local function focus_app_name(app, opts)
  if type(app) == "string" and app ~= "" then return app end
  if type(opts) ~= "table" then return nil end
  return opts.focus_app or opts.app
end

function ac.desktop.focus_app(app, opts)
  opts = opts or {}
  local name = focus_app_name(app, opts)
  if type(name) ~= "string" or name == "" then
    return { ok = true, data = { focused = false } }
  end
  local allow_error = option_value(opts, "allow_error", nil, false) == true
  if not context.dry_run and option_value(opts, "wake_desktop", nil, true) ~= false then
    local inspected = ac.request("desktop.status", {}, { allow_error = true })
    local session = inspected.data and (inspected.data.session or inspected.data) or {}
    local wake = nil
    if inspected.ok == true and session.detection_supported == true then
      if session.ready ~= true then
        wake = ac.request("desktop.wake", { force = false }, { allow_error = true })
      end
    elseif inspected.ok ~= true then
      wake = inspected
    end
    if wake and (wake.ok ~= true or not wake.data or wake.data.ready ~= true) then
      local code = wake.error and wake.error.code or "desktop_session_unavailable"
      local message = wake.error and wake.error.message or "desktop did not become ready after wake"
      if not allow_error then
        error("compute step focus-wake failed: " .. tostring(message), 2)
      end
      return {
        ok = true,
        data = {
          results = {{
            ok = false,
            id = "focus-wake",
            code = code,
            error = message,
          }},
          requested = 1,
          executed = 1,
          failed = 1,
          stopped_on_error = true,
        },
      }
    end
  end
  return ac.batch({
    { id = "focus-launch", method = "app.launch", params = { name = name } },
    {
      id = "focus-frontmost",
      method = "desktop.wait",
      params = {
        frontmost = name,
        timeout_ms = option_value(opts, "timeout_ms", nil, 10000),
        poll_ms = option_value(opts, "poll_ms", nil, 200),
      },
    },
  }, {
    allow_error = allow_error,
    allow_start = option_value(opts, "allow_start", nil, nil),
  })
end

function ac.desktop.with_app(ctx, app, opts, fn)
  opts = opts or {}
  if type(fn) ~= "function" then
    error("ac.desktop.with_app requires a function", 2)
  end

  local purpose = option_value(opts, "purpose", nil, "desktop automation")
  local control_step = option_value(opts, "control_step", nil, "desktop-control")
  if control_step ~= false and ctx and ctx.progress then
    ctx:progress({ step = control_step, purpose = purpose })
  end

  return ac.session.with_desktop_control({
    scope = option_value(opts, "scope", nil, nil),
    daemon_session = option_value(opts, "daemon_session", nil, nil),
    owner = option_value(opts, "owner", nil, "lua-app"),
    purpose = purpose,
    ttl_ms = option_value(opts, "ttl_ms", nil, 60000),
    wait_ms = option_value(opts, "wait_ms", nil, 0),
    max_runtime_ms = option_value(opts, "max_runtime_ms", nil, 0),
  }, function()
    local launch_step = option_value(opts, "launch_step", nil, "launch-app")
    if launch_step ~= false and ctx and ctx.progress then
      ctx:progress({ step = launch_step })
    end
    ac.desktop.focus_app(app, {
      timeout_ms = option_value(opts, "focus_timeout_ms", nil, option_value(opts, "timeout_ms", nil, 10000)),
      poll_ms = option_value(opts, "focus_poll_ms", nil, option_value(opts, "poll_ms", nil, 200)),
      allow_error = option_value(opts, "focus_allow_error", nil, false),
      allow_start = option_value(opts, "allow_start", nil, nil),
    })
    return fn()
  end)
end

function ac.desktop.batch_for_app(app, steps, opts)
  opts = opts or {}
  local name = focus_app_name(app, opts)
  if type(name) == "string" and name ~= "" then
    ac.desktop.focus_app(name, {
      timeout_ms = option_value(opts, "focus_timeout_ms", nil, option_value(opts, "timeout_ms", nil, 10000)),
      poll_ms = option_value(opts, "focus_poll_ms", nil, option_value(opts, "poll_ms", nil, 200)),
      allow_error = option_value(opts, "focus_allow_error", nil, false),
      allow_start = option_value(opts, "allow_start", nil, nil),
    })
  end
  return ac.batch(steps or {}, {
    allow_error = option_value(opts, "allow_error", nil, false) == true,
    allow_start = option_value(opts, "allow_start", nil, nil),
  })
end

function ac.desktop.step_for_app(app, id, method, params, opts)
  return ac.batch_result(ac.desktop.batch_for_app(app, {
    { id = id, method = method, params = params or {} },
  }, opts or {}), id)
end

function ac.desktop.remember_screenshot(store, data)
  data = data or {}
  if type(data.path) == "string" and data.path ~= "" and (data.width == nil or data.height == nil) then
    local ok, info = pcall(function()
      return ac.request("image.info", { path = data.path }, { allow_error = true })
    end)
    if ok and info and info.ok and type(info.data) == "table" then
      data.width = data.width or info.data.width
      data.height = data.height or info.data.height
    end
  end
  if type(store) == "table" then
    store.last_screenshot_bounds = data.capture_bounds or data.frontmost_window_bounds or data.region
    store.last_screenshot_image_width = data.width
    store.last_screenshot_image_height = data.height
  end
  if type(data.path) == "string" and data.path ~= "" then
    data.__ac_image_path = data.path
  end
  return data
end

function ac.desktop.capture_screenshot(store, opts)
  opts = opts or {}
  local params = {
    max_dimension = option_value(opts, "max_dimension", nil, 1200),
    frontmost_window_only = option_value(opts, "frontmost_window_only", nil, false),
  }
  local path = option_value(opts, "path", "output_path", nil)
  if path ~= nil then params.path = path end
  return ac.desktop.remember_screenshot(store, response_data(ac.screenshot(nil, params)))
end

function ac.desktop.capture_required_screenshot(ctx, store, opts)
  opts = opts or {}
  local step = option_value(opts, "progress_step", nil, nil)
  if step ~= nil and ctx and ctx.progress then
    ctx:progress({ step = step })
  end
  local screenshot = ac.desktop.capture_screenshot(store, opts)
  local path = screenshot.__ac_image_path or screenshot.path or screenshot.image
  if type(path) ~= "string" or path == "" then
    error(option_value(opts, "error_message", nil, "screenshot did not return an image path"), 2)
  end
  screenshot.__ac_image_path = path
  return screenshot
end

function ac.desktop.screenshot_result(store, opts)
  opts = opts or {}
  local screenshot = ac.desktop.capture_required_screenshot(nil, store, opts)
  local result = {
    screenshot = screenshot,
    image = screenshot.__ac_image_path,
    __ac_image_path = screenshot.__ac_image_path,
  }
  local reason = option_value(opts, "reason", nil, nil)
  if ac.text.present(reason) then
    result.reason = reason
    result.ignored = option_value(opts, "ignored", nil, true)
  end
  return ac.tool_result.ok(result)
end

function ac.desktop.screenshot_state(screenshot, opts)
  opts = opts or {}
  local coordinate_space = option_value(opts, "coordinate_space", nil, "model_1000")
  local coordinate_rule = option_value(opts, "coordinate_rule", nil, nil)
  if coordinate_rule == nil then
    if coordinate_space == "model_1000" or coordinate_space == "image_1000" then
      coordinate_rule = "x and y both range from 0 to 1000 across the screenshot"
    elseif coordinate_space == "screenshot_pixels" or coordinate_space == "image_pixels" then
      coordinate_rule = "rect coordinates are pixels in the screenshot image"
    elseif coordinate_space == "normalized" then
      coordinate_rule = "x and y both range from 0 to 1 across the screenshot"
    else
      coordinate_rule = "rect coordinates use " .. tostring(coordinate_space)
    end
  end
  return {
    coordinate_space = coordinate_space,
    coordinate_rule = coordinate_rule,
    width = screenshot and screenshot.width or nil,
    height = screenshot and screenshot.height or nil,
  }
end

function ac.desktop.vision_task(ctx, spec)
  spec = spec or {}
  local store = spec.store or {}
  local coordinate_space = option_value(spec, "coordinate_space", nil, "model_1000")

  local function capture_and_prepare()
    local screenshot = ac.desktop.capture_required_screenshot(ctx, store, merge({
      progress_step = option_value(spec, "screenshot_step", nil, "screenshot"),
      max_dimension = option_value(spec, "max_dimension", nil, 1200),
      frontmost_window_only = option_value(spec, "frontmost_window_only", nil, true),
    }, spec.screenshot or {}))

    local data = merge({}, spec.data or {})
    data.screenshot = ac.desktop.screenshot_state(screenshot, {
      coordinate_space = coordinate_space,
      coordinate_rule = option_value(spec, "coordinate_rule", nil, nil),
    })
    local user_content = ac.micro_agent.user_content(data, screenshot)
    local out = {
      store = store,
      screenshot = screenshot,
      data = data,
      user_content = user_content,
    }

    if type(spec.agent) == "table" then
      local agent = merge({}, spec.agent)
      agent.user_content = agent.user_content or user_content
      if agent.state == nil then
        agent.state = data
      end
      out.result = ac.micro_agent.run(ctx, agent)
    end

    return out
  end

  local app = focus_app_name(spec.app, spec)
  if type(app) == "string" and app ~= "" then
    return ac.desktop.with_app(ctx, app, spec, capture_and_prepare)
  end
  return capture_and_prepare()
end

function ac.desktop.screenshot_for_app(app, store, opts)
  opts = opts or {}
  local name = focus_app_name(app, opts)
  if type(name) == "string" and name ~= "" then
    ac.desktop.focus_app(name, {
      timeout_ms = option_value(opts, "focus_timeout_ms", nil, option_value(opts, "timeout_ms", nil, 10000)),
      poll_ms = option_value(opts, "focus_poll_ms", nil, option_value(opts, "poll_ms", nil, 200)),
      allow_error = option_value(opts, "focus_allow_error", nil, false),
      allow_start = option_value(opts, "allow_start", nil, nil),
    })
  end
  return ac.desktop.capture_screenshot(store, opts)
end

function ac.desktop.latest_screenshot_bounds(store)
  local bounds = type(store) == "table" and store.last_screenshot_bounds or nil
  if type(bounds) ~= "table" or bounds.available == false then
    return nil
  end
  local width = tonumber(bounds.width) or 0
  local height = tonumber(bounds.height) or 0
  if width <= 0 or height <= 0 then
    return nil
  end
  return {
    x = tonumber(bounds.x) or 0,
    y = tonumber(bounds.y) or 0,
    width = width,
    height = height,
  }
end

function ac.desktop.latest_screenshot_frame(store)
  local bounds = ac.desktop.latest_screenshot_bounds(store)
  if not bounds then return nil end
  local image_width = tonumber(type(store) == "table" and store.last_screenshot_image_width or nil) or 0
  local image_height = tonumber(type(store) == "table" and store.last_screenshot_image_height or nil) or 0
  if image_width <= 0 or image_height <= 0 then
    return nil
  end
  bounds.image_width = image_width
  bounds.image_height = image_height
  return bounds
end

function ac.desktop.rect_to_screen(store, rect, normalized, opts)
  opts = opts or {}
  local left = tonumber(rect and rect.left) or 0
  local top = tonumber(rect and rect.top) or 0
  local right = tonumber(rect and rect.right) or 0
  local bottom = tonumber(rect and rect.bottom) or 0

  local coordinate_space = option_value(opts, "coordinate_space", nil, nil)
  if coordinate_space == nil then
    if normalized == false then
      coordinate_space = "screen_pixels"
    elseif normalized == true then
      coordinate_space = "normalized"
    else
      coordinate_space = "screenshot_pixels"
    end
  end

  if coordinate_space == "screen_pixels" then
    return {
      left = math.floor(left),
      top = math.floor(top),
      right = math.floor(right),
      bottom = math.floor(bottom),
    }
  end

  local bounds = ac.desktop.latest_screenshot_bounds(store)
  if not bounds then
    if option_value(opts, "require_screenshot", nil, false) then
      return nil, "requires a prior screenshot so rects map to the latest visible window"
    end
    local state = ac.state()
    local screen = state and state.data and state.data.screen or {}
    bounds = {
      x = 0,
      y = 0,
      width = tonumber(screen.width) or 1,
      height = tonumber(screen.height) or 1,
    }
  end

  if coordinate_space == "screenshot_pixels" or coordinate_space == "image_pixels" then
    local frame = ac.desktop.latest_screenshot_frame(store)
    if not frame then
      return nil, "requires a prior screenshot with image dimensions so pixel rects map to the latest visible window"
    end
    left = left / frame.image_width
    right = right / frame.image_width
    top = top / frame.image_height
    bottom = bottom / frame.image_height
    bounds = frame
  elseif coordinate_space == "model_1000" or coordinate_space == "image_1000" then
    local frame = ac.desktop.latest_screenshot_frame(store)
    if not frame then
      return nil, "requires a prior screenshot with image dimensions so 0-1000 rects map to the latest visible window"
    end
    left = left / 1000
    right = right / 1000
    top = top / 1000
    bottom = bottom / 1000
    bounds = frame
  elseif coordinate_space ~= "normalized" then
    return nil, "unknown rectangle coordinate space: " .. tostring(coordinate_space)
  end

  return {
    left = math.floor(bounds.x + left * bounds.width),
    top = math.floor(bounds.y + top * bounds.height),
    right = math.floor(bounds.x + right * bounds.width),
    bottom = math.floor(bounds.y + bottom * bounds.height),
  }
end

function ac.desktop.click_rect(rect, opts)
  opts = opts or {}
  local screen_rect, err = ac.desktop.rect_to_screen(opts.store, rect, option_value(opts, "normalized", nil, nil), opts)
  if not screen_rect then
    return nil, err
  end
  local params = {
    rect = screen_rect,
    humanize = opts.humanize,
    jitter = opts.jitter,
    button = option_value(opts, "button", nil, "left"),
    click_count = option_value(opts, "click_count", nil, 1),
    rect_click_x_fraction = option_value(opts, "rect_click_x_fraction", nil, 0.5),
    rect_click_y_fraction = option_value(opts, "rect_click_y_fraction", nil, 0.5),
  }
  local name = focus_app_name(nil, opts)
  if type(name) == "string" and name ~= "" then
    return ac.desktop.step_for_app(name, option_value(opts, "id", nil, "click"), "mouse.click", params, opts)
  end
  return response_data(ac.request("mouse.click", params))
end

function ac.desktop.click_rect_and_screenshot(store, rect, opts)
  opts = opts or {}
  local click, err = ac.desktop.click_rect(rect, {
    store = store,
    humanize = opts.humanize,
    jitter = opts.jitter,
    normalized = option_value(opts, "normalized", nil, nil),
    coordinate_space = option_value(opts, "coordinate_space", nil, nil),
    require_screenshot = option_value(opts, "require_screenshot", nil, false),
    focus_app = option_value(opts, "focus_app", nil, nil),
    focus_timeout_ms = option_value(opts, "focus_timeout_ms", nil, 10000),
    focus_poll_ms = option_value(opts, "focus_poll_ms", nil, 200),
    focus_allow_error = option_value(opts, "focus_allow_error", nil, false),
    button = option_value(opts, "button", nil, "left"),
    click_count = option_value(opts, "click_count", nil, 1),
    rect_click_x_fraction = option_value(opts, "rect_click_x_fraction", nil, 0.5),
    rect_click_y_fraction = option_value(opts, "rect_click_y_fraction", nil, 0.5),
  })
  if not click then
    return ac.tool_result.error({
      code = "invalid_input",
      message = tostring(option_value(opts, "name", nil, "click_rect")) .. " " .. tostring(err),
    })
  end

  local screenshot = ac.desktop.capture_required_screenshot(nil, store, opts)
  return ac.tool_result.ok({
    clicked = true,
    click = click,
    screenshot = screenshot,
    image = screenshot.__ac_image_path,
    __ac_image_path = screenshot.__ac_image_path,
  })
end

function ac.desktop.type_and_screenshot(text, store, opts)
  opts = opts or {}
  local typed = response_data(ac.request("keyboard.type", {
    text = ac.value.string(text),
    paste = option_value(opts, "paste", nil, false) == true,
    humanize = opts.humanize,
    jitter = opts.jitter,
    hold_ms = opts.hold_ms,
  }))
  local screenshot = ac.desktop.capture_required_screenshot(nil, store, opts)
  return ac.tool_result.ok({
    typed = typed,
    screenshot = screenshot,
    image = screenshot.__ac_image_path,
    __ac_image_path = screenshot.__ac_image_path,
  })
end

function ac.desktop.press_and_screenshot(keys, store, opts)
  opts = opts or {}
  local pressed = response_data(ac.request("keyboard.press", {
    keys = keys,
    humanize = opts.humanize,
    jitter = opts.jitter,
    hold_ms = option_value(opts, "hold_ms", nil, nil),
  }, {
    allow_error = option_value(opts, "allow_error", nil, false) == true,
  }))
  local screenshot = ac.desktop.capture_required_screenshot(nil, store, opts)
  return ac.tool_result.ok({
    pressed = pressed,
    screenshot = screenshot,
    image = screenshot.__ac_image_path,
    __ac_image_path = screenshot.__ac_image_path,
  })
end

runtime.response_data = response_data
runtime.focus_app_name = focus_app_name
