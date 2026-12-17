local runtime = ...
local merge = runtime.merge
local log_line = runtime.log_line
local usage_fields = runtime.usage_fields
local count_tool_calls = runtime.count_tool_calls
local content_char_count = runtime.content_char_count
local reasoning_char_count = runtime.reasoning_char_count
local summarize_action_params = runtime.summarize_action_params
local ac = runtime.ac

ac.image = {}
function ac.image.info(path)
  return ac.request("image.info", { path = path })
end
function ac.image.split(path, opts)
  return ac.request("image.split", merge({ path = path }, opts or {}))
end

ac.llm = {}
function ac.llm.chat(spec)
  spec = spec or {}
  log_line("inference", "request", summarize_action_params("model.chat", spec))
  local started_at = __clock()
  local result = ac.request("model.chat", spec, { allow_error = true })
  local elapsed_ms = math.floor((__clock() - started_at) * 1000)
  if not result.ok then
    log_line("inference", "failed", {
      elapsed_ms = elapsed_ms,
      code = result.error and result.error.code,
      error = result.error,
      provider = spec.provider,
      model = spec.model,
    })
    error("compute model.chat failed: " .. tostring((type(result.error)=="table" and result.error.message or result.error) or result.code), 2)
  end

  local data = result.data or result
  local message = data.message or {}
  if type(message) == "table" and message.finish_reason == nil then
    message.finish_reason = data.finish_reason
  end
  local usage = usage_fields(data.usage)
  log_line("inference", "response", {
    elapsed_ms = elapsed_ms,
    provider = data.provider or spec.provider,
    model = data.model or spec.model,
    content_chars = content_char_count(message),
    reasoning_chars = reasoning_char_count(message),
    finish_reason = data.finish_reason,
    tool_calls = count_tool_calls(message),
    prompt_tokens = usage.prompt_tokens,
    completion_tokens = usage.completion_tokens,
    total_tokens = usage.total_tokens,
  })
  return data
end

ac.models = {}
function ac.models.main_fabric(model_or_opts)
  if type(model_or_opts) == "string" then return model_or_opts end
  local opts = type(model_or_opts) == "table" and model_or_opts or {}
  if opts.model ~= nil then return opts.model end
  return nil
end
function ac.models.openrouter(model)
  return model
end
function ac.models.openai_compatible(model)
  return model
end
