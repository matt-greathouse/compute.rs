local ac = require("compute")

local commands = {}
local store = {}
local common = {
  store = store,
  coordinate_space = "model_1000",
  require_screenshot = true,
  observe_after_action = true,
  max_dimension = 1200,
}

local function command_from_tool(name, tool, transform)
  commands[name] = {
    description = tool.description,
    input = tool.input,
    run = function(ctx, args)
      if name == "scroll" and args and args.anchor_rect then
        ac.desktop.capture_required_screenshot(ctx, store, common)
      end
      local response = tool.handler(ctx, args or {})
      if type(response) ~= "table" or response.ok ~= true then
        local failure = type(response) == "table" and response.error or {}
        error(tostring(failure.message or failure.code or "desktop operation failed"), 2)
      end
      local result = response.result or {}
      if transform then return transform(result) end
      local image = result.image or result.__ac_image_path
      return ac.mcp.result({
        text = name .. " completed",
        structured = result,
        images = type(image) == "string" and image ~= "" and
          {{ path = image, mime_type = "image/png" }} or {},
      })
    end,
  }
end

command_from_tool("observe", ac.tools.observe_desktop({
  store = store,
  coordinate_space = "model_1000",
  max_dimension = 1200,
  include_accessibility = false,
}), function(result)
  local image = result.image or result.__ac_image_path
  result.suggested_app = result.app and result.app.suggested_app
  return ac.mcp.result({
    text = "Current desktop observation",
    structured = result,
    images = image and {{ path = image, mime_type = "image/png" }} or {},
  })
end)

commands.click = {
  description = "Click the center of a visible rectangle using an explicit coordinate space and native pointer input.",
  input = {
    rect = ac.schemas.rect_like(),
    coordinate_space = {
      type = "string",
      required = true,
      enum = { "model_1000", "screen_pixels", "screenshot_pixels" },
    },
    button = {
      type = "string",
      default = "left",
      enum = { "left", "right", "middle" },
    },
    click_count = {
      type = "integer",
      default = 1,
      minimum = 1,
      maximum = 5,
    },
    application = { type = "string" },
    humanize = { type = "boolean" },
    jitter = { type = "number", minimum = 0, maximum = 0.6 },
  },
  run = function(ctx, args)
    -- Each invocation has a fresh worker. Get the current display scale before mapping pixels.
    if args.coordinate_space ~= "screen_pixels" then
      ac.desktop.capture_required_screenshot(ctx, store, common)
    end
    local tool = ac.tools.click_box({
      store = store,
      coordinate_space = args.coordinate_space,
      require_screenshot = true,
      observe_after_action = true,
      focus_app = args.application,
      max_dimension = 1200,
    })
    local response = tool.handler(ctx, args)
    if type(response) ~= "table" or response.ok ~= true then
      local failure = type(response) == "table" and response.error or {}
      error(tostring(failure.message or failure.code or "click failed"), 2)
    end
    local result = response.result or {}
    local image = result.image or result.__ac_image_path
    return ac.mcp.result({
      text = "click completed",
      structured = result,
      images = image and {{ path = image, mime_type = "image/png" }} or {},
    })
  end,
}
command_from_tool("type_text", ac.tools.type_text(common))
command_from_tool("press_key", ac.tools.press_key(common))
command_from_tool("scroll", ac.tools.scroll(common))
command_from_tool("open_application", ac.tools.activate_app(common))
command_from_tool("focus_application", ac.tools.activate_app(common))
command_from_tool("wait_stable", ac.tools.wait_stable())

commands.status = {
  description = "Report permissions, desktop lock/readiness state, active application, screen size, and the current control lease.",
  input = {},
  run = function()
    local state = ac.state()
    local lease = ac.request("session.status", {
      scope = ac.session.scope(),
    }, { allow_error = true })
    return ac.mcp.result({
      text = "Computer status",
      structured = {
        state = state.data or state,
        lease = lease.data or {
          ok = lease.ok,
          code = lease.code,
        },
      },
    })
  end,
}

return ac.app {name="desktop",title="Desktop",version="3.0.0",commands=commands}
