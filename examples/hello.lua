local compute = require("compute")
local app = compute.app { name = "hello", title = "Hello", version = "1.0.0" }

app:command("greet", {
  description = "Greet someone by name.",
  input = { name = compute.string() },
  output = { greeting = compute.string() },
  run = function(ctx, input)
    ctx:progress({ step = "greeting" })
    return { greeting = "Hello, " .. input.name .. "!" }
  end,
})

return app
