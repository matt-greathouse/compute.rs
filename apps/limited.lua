local c = require("compute")
local commands = {}
local function tool(name, description, input, method)
  if method:match("^keyboard%.") or method:match("^mouse%.") then
    input.humanize = { type = "boolean" }
    input.jitter = { type = "number", minimum = 0, maximum = 0.6 }
  end
  commands[name] = {
    description = description, input = input,
    run = function(_, args) return c.request(method, args).data end,
  }
end
tool("status", "Check whether the desktop is ready.", {}, "desktop.status")
tool("observe", "Inspect the allowed foreground application and window geometry.", {}, "app.active")
tool("open_application", "Launch or focus an allowed application.", {name=c.string()}, "app.launch")
tool("focus_application", "Focus an allowed window by ID.", {id=c.string()}, "window.activate")
tool("type_text", "Type plain text into a verified foreground application.", {text=c.string(),focus_pid=c.integer()}, "keyboard.type")
tool("press_key", "Press one navigation or editing key.", {keys=c.string(),focus_pid=c.integer()}, "keyboard.press")
if c.integration_info.web then
  tool("open_website", "Open an allowed HTTPS site in the managed browser.", {url=c.string()}, "browser.open")
end
if c.integration_info.pointer then
  tool("click", "Click a verified point in screen pixels.", {x=c.integer(),y=c.integer(),focus_pid=c.integer()}, "mouse.click")
  tool("scroll", "Scroll at a verified point in screen pixels.", {x=c.integer(),y=c.integer(),dy=c.integer(),focus_pid=c.integer()}, "mouse.scroll")
end
return c.app {name="desktop",title="Desktop",version="3.0.0",commands=commands}
