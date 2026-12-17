-- Only this environment is visible to user code. Keep private runtime state out
-- of the returned tables, even through callbacks, schema loading and require.
local full, modules = ...
local c = {}
for _, name in ipairs({"string","integer","number","boolean","object","array"}) do
  c[name] = full[name]
end
c.json = { encode=full.json.encode, decode=full.json.decode, null=full.json.null, array=full.json.array }
c.app = full.app
local methods = {
  desktop={"status","state","wait"}, window={"list","active","activate"},
  app={"active","launch","activate"}, keyboard={"type","press"}, mouse={"click","move","scroll"},
  browser={"open"}, integration={"invoke"},
}
local permitted = {}
for group, names in pairs(methods) do
  local api = {}
  for _,name in ipairs(names) do
    local key = group .. "." .. name
    permitted[key] = true
    api[name] = function(p) return c.request(key, p) end
  end
  if group == "app" then
    local define = c.app
    c.app = setmetatable(api,{__call=function(_,spec) return define(spec) end})
  else c[group] = api end
end
function c.request(method, params)
  if not permitted[method] then error({code="permission_denied", message="Method unavailable in Limited Access"}) end
  local result = full.request(method, params, {allow_error=true})
  if not result.ok then error(result.error) end
  return result
end
local env = {}
for _, name in ipairs({"assert","error","ipairs","next","pairs","pcall","select","tonumber","tostring","type","xpcall"}) do
  env[name] = _G[name]
end
for _, k in ipairs({"string","table","math","utf8"}) do
  env[k] = {}
  for name, value in pairs(_G[k]) do
    if name ~= "dump" then env[k][name] = value end
  end
end
local loaded = {compute=c}
function env.require(id)
  if loaded[id] ~= nil then return loaded[id] end
  local source = assert(modules[id], "Only packaged modules are available")
  local run = assert(load(source, id, "t", env))
  loaded[id] = true
  loaded[id] = run() or true
  return loaded[id]
end
return env
