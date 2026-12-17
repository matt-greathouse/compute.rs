local c = require("compute")
local app = c.integration_info
local commands = {}
local descriptions = {
  launch = "Launch or focus the application.",
  focus = "Focus a running window.",
  observe = "Inspect the verified application window.",
  search = "Search in the application without submitting a message.",
  open_channel = "Open a channel by name using the Discord quick switcher.",
  open_library_page = "Open the library page for a numeric Steam app ID without launching it.",
  open_url = "Open a web URL in the managed profile.",
  new_tab = "Open a blank tab in the managed profile.",
  list_tabs = "List visible managed tabs and their target IDs.",
  activate_tab = "Select a managed tab by target ID in the current window.",
  back = "Go back.",
  forward = "Go forward.",
  reload = "Reload the current page.",
}
for _, action in ipairs(app.capabilities) do
  local input = {}
  if action == "search" or action == "open_channel" or action == "open_library_page" then
    input.query = c.string()
  elseif action == "open_url" then
    input.url = c.string()
  elseif action == "activate_tab" then
    input.target_id = c.string()
  end
  commands[action] = {
    description = app.title .. " · " .. descriptions[action],
    input = input,
    run = function(_, args)
      args.action, args.app = action, app.id
      local answer = c.integration.invoke(args).data
      if answer.image then
        return c.mcp.result { text = app.title, structured = answer, images = {{path=answer.image, mime_type="image/png"}} }
      end
      return answer
    end,
  }
end
return c.app { name = app.id, title = app.title, version = "3.0.0", commands = commands }
