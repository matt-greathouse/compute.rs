local ac = require("compute")

return ac.app { name = "reserved-command-test",
  commands = {
    ["compute_collision"] = {
      input = {},
      output = {},
      run = function() return {} end,
    },

  }
}
