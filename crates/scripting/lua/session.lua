local runtime = ...
local context = runtime.context
local merge = runtime.merge
local ac = runtime.ac

ac.session = {}
function ac.session.token() return context.control_session or "" end
function ac.session.scope() return context.control_scope or "desktop:local" end
function ac.session.acquire(opts)
  opts = merge({
    scope = context.control_scope or "desktop:local",
    daemon_session = context.session or "default",
    owner = "lua-app",
    purpose = "desktop automation",
    ttl_ms = 60000,
    wait_ms = 0,
    max_runtime_ms = 0,
  }, opts or {})
  local result = ac.request("session.acquire", opts, { allow_error = true, allow_start = true })
  if result.ok and result.data and result.data.session and type(result.data.session.token) == "string" then
    context.control_session = result.data.session.token
    context.control_scope = opts.scope
  end
  return result
end
function ac.session.resume(opts)
  opts = merge({
    scope = context.control_scope or "desktop:local",
    daemon_session = context.session or "default",
    owner = "lua-app",
    purpose = "desktop automation",
    ttl_ms = 60000,
    wait_ms = 0,
    max_runtime_ms = 0,
  }, opts or {})
  local result = ac.request("session.resume", opts, { allow_error = true, allow_start = true })
  if result.ok and result.data and result.data.session and type(result.data.session.token) == "string" then
    context.control_session = result.data.session.token
    context.control_scope = opts.scope
  end
  return result
end
function ac.session.renew(ttl_ms)
  if type(ttl_ms) == "table" then ttl_ms = ttl_ms.ttl_ms end
  return ac.request("session.renew", { token = context.control_session or "", ttl_ms = tonumber(ttl_ms) or nil }, { allow_error = true })
end
function ac.session.release()
  local result = ac.request("session.release", { token = context.control_session or "" }, { allow_error = true })
  if result.ok then
    context.control_session = ""
  end
  return result
end
function ac.session.with_desktop_control(opts, fn)
  if type(opts) == "function" and fn == nil then
    fn = opts
    opts = {}
  end
  if type(fn) ~= "function" then
    error("ac.session.with_desktop_control requires a function", 2)
  end
  opts = merge({
    scope = context.control_scope or "desktop:local",
    daemon_session = context.session or "default",
    owner = "lua-app",
    purpose = "desktop automation",
    ttl_ms = 60000,
    wait_ms = 0,
    max_runtime_ms = 0,
  }, opts or {})
  local previous_control_opts = context.active_control_opts
  context.active_control_opts = opts

  local acquired = false
  if context.control_session == nil or context.control_session == "" then
    local lease = ac.session.resume(opts)
    if not lease.ok then
      error("could not acquire desktop control session: " .. tostring(lease.error and lease.error.message or "lease unavailable"), 2)
    end
    acquired = lease.data and lease.data.session and type(lease.data.session.token) == "string"
    if not acquired and not context.dry_run then
      error("could not acquire desktop control session: missing session token", 2)
    end
  else
    ac.session.renew(opts.ttl_ms)
  end

  local ok, result = xpcall(fn, tostring)
  if acquired then
    ac.session.release()
  end
  context.active_control_opts = previous_control_opts
  if not ok then
    error(result, 0)
  end
  return result
end
