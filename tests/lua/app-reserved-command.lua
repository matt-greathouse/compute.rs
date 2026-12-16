local ac = require("compute")

local app = ac.app({ name = "reserved-command-test" })
app:command("compute_collision", {
  input = {},
  output = {},
  run = function() return {} end,
})

return app
