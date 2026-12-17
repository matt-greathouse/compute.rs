local runtime = ...
local context = runtime.context
local merge = runtime.merge
local trace = runtime.trace
local ac = runtime.ac
local run_deferred = runtime.run_deferred
local handle_app_mode = runtime.handle_app_mode
local define_app = runtime.define_app

setmetatable(ac.app, { __call = function(_, spec) return define_app(spec) end })
for _, field_type in ipairs({ "string", "number", "integer", "boolean", "object", "array" }) do
  ac[field_type] = function(options)
    return merge({type = field_type, required = true}, options)
  end
end
package.loaded["compute"] = ac
return function(chunk, ...)
  local ok, result = xpcall(chunk, function(e) return e end, ...)
  if ok and context.vars.__ac_app_mode then
    ok, result = xpcall(handle_app_mode, tostring, result)
  elseif ok then
    result = {ok=true, data={result=result,trace=trace}}
  end
  local cleaned, errors = run_deferred()
  if not ok then
    if type(result)=="table" and result.code=="permission_denied" then
      result = {ok=false,code=result.code,error=tostring(result.message)}
    else
      result = {ok=false,code="script_failed",error=tostring(result)}
    end
  end
  if not cleaned then result = {ok=false,code="cleanup_failed",error=table.concat(errors, "\n")} end
  return result
end
