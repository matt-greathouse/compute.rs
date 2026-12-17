local ac = require("compute")

local result = ac.request("model.chat", {
  base_url = "https://inference.example.test/v1",
  model = "qwen36-27b",
  api_key = "",
  messages = {
    { role = "user", content = "ping" },
  },
}, { allow_error = true })

return {
  ok = result.ok,
  code = result.error.code,
}
