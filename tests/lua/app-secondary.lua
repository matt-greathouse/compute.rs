local ac = require("compute")

local app = ac.app({
  name = "secondary-app",
  title = "Secondary App",
  version = "1.0.0",
})

app:command("echo", {
  description = "Identify the secondary app",
  input = {
    message = { type = "string", required = true },
  },
  output = {
    message = { type = "string" },
    source = { type = "string" },
  },
  run = function(_, args)
    return {
      message = args.message,
      source = "secondary",
    }
  end,
})

app:command("undescribed", {
  input = {},
  output = {
    source = { type = "string" },
  },
  run = function()
    return { source = "secondary" }
  end,
})

return app
