local ac = require("compute")

ac.batch({
  {
    id = "needs-key",
    method = "model.chat",
    params = {
      base_url = "https://inference.example.test/v1",
      model = "qwen36-27b",
      api_key = "",
      messages = {
        { role = "user", content = "ping" },
      },
    },
  },
})

return {
  unreachable = true,
}
