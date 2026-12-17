local runtime = ...
local json = runtime.json
local context = runtime.context
local merge = runtime.merge
local log_line = runtime.log_line
local ac = runtime.ac

function ac.role(role, name)
  if name == nil then return "role:" .. tostring(role) end
  return 'role:' .. tostring(role) .. '[name="' .. tostring(name):gsub("\\", "\\\\"):gsub('"', '\\"') .. '"]'
end

ac.target = {}
function ac.target.find(query, opts) return ac.request("target.find", merge({ query = query }, opts)) end
function ac.target.resolve(target, opts) return ac.request("target.resolve", merge({ target = target }, opts)) end
function ac.target.explain(target, opts) return ac.request("target.explain", merge({ target = target }, opts)) end

function ac.get(target, field) return ac.request("target.get", { target = target, field = field or "all" }) end
function ac.click(target, opts) return ac.request("mouse.click", merge({ target = target }, opts)) end
function ac.click_rect(rect, opts) return ac.request("mouse.click", merge({ rect = rect }, opts)) end
function ac.mouse_click(x, y, opts) return ac.click("point:" .. tostring(x) .. "," .. tostring(y), opts) end
function ac.mouse_move(x, y, opts) return ac.request("mouse.move", merge({ x = x, y = y }, opts)) end
function ac.mouse_drag(from_x, from_y, to_x, to_y, opts)
  return ac.request("mouse.drag", merge({ from = "point:" .. tostring(from_x) .. "," .. tostring(from_y), to = "point:" .. tostring(to_x) .. "," .. tostring(to_y) }, opts))
end
function ac.mouse_down(button, opts) return ac.request("mouse.down", merge({ button = button or "left" }, opts)) end
function ac.mouse_up(button, opts) return ac.request("mouse.up", merge({ button = button or "left" }, opts)) end
function ac.press(keys, opts) return ac.request("keyboard.press", merge({ keys = keys }, opts)) end
function ac.type(text, opts) return ac.request("keyboard.type", merge({ text = text, paste = false }, opts)) end
function ac.scroll(dy, dx, opts) return ac.request("mouse.scroll", merge({ dy = dy, dx = dx or 0 }, opts)) end
function ac.scroll_read(direction, opts)
  local dy = direction == "up" and 360 or -360
  return ac.scroll(dy, 0, merge({ duration_ms = 1400, steps = 56, jitter = 0.08, samples = 4, center_anchor = true }, opts))
end

ac.observe = {}
function ac.observe.events(limit) return ac.request("observe.events", { limit = limit }) end
function ac.observe.frames(event, limit) return ac.request("observe.frames", { event = event or "last", limit = limit }) end

ac.clipboard = {}
function ac.clipboard.read() return ac.request("clipboard.read") end
function ac.clipboard.write(text) return ac.request("clipboard.write", { text = text }) end
function ac.clipboard.paste() return ac.request("clipboard.paste") end

function ac.retry(attempts, fn)
  local last_error = nil
  for i = 1, attempts do
    local ok, result = pcall(fn, i)
    if ok then return result end
    last_error = result
  end
  error(last_error, 2)
end

function ac.agent_step(spec)
  if not context.agent_stdio then
    error("agent_step requires compute run --agent-stdio", 2)
  end
  io.stdout:write(json.encode({ type = "agent_step", spec = spec }) .. "\n")
  io.stdout:flush()
  local line = io.stdin:read("*l")
  if not line then
    error("agent_step ended without a response line on stdin", 2)
  end
  return json.decode(line)
end

function ac.log(message)
  log_line("log", tostring(message))
end

-- Build table-based actions from the same registry as CLI discovery.
-- Session transitions manage the worker's lease and have dedicated functions.
for _, method in ipairs(runtime.methods) do
  local group, action = method:match("^([a-z_]+)%.([a-z_]+)$")
  if group and group ~= "daemon" then
    ac[group] = ac[group] or {}
    local helper = ac[group][action]
    if not helper or group ~= "session" then
      ac[group][action] = function(params, opts)
        if helper and type(params) ~= "table" then
          return helper(params, opts)
        end
        return ac.request(method, params or {}, opts)
      end
    end
  end
end
