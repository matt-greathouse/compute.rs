local compute = require("compute")
return compute.app {
  name = "hello", title = "Hello", version = "2.0.0",
  commands = {

    ["greet"] = {
      description = "Greet someone by name.",
      input = { name = compute.string() },
      output = { greeting = compute.string() },
      run = function(ctx, input)
        ctx:progress({ step = "greeting" })
        return { greeting = "Hello, " .. input.name .. "!" }
      end,
    },

  }
}
