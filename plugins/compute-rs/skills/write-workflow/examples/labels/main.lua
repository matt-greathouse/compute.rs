local compute = require("compute")

return compute.app {
  name = "labels",
  title = "Numbered labels",
  version = "1.0.0",
  commands = {
    generate = {
      description = "Make one numbered label per line.",
      input = {
        prefix = compute.string(),
        count = compute.integer { minimum = 1, maximum = 100 },
      },
      output = { text = compute.string() },
      run = function(ctx, input)
        local lines = {}
        for i = 1, input.count do
          lines[i] = input.prefix .. " " .. i
        end
        return { text = table.concat(lines, "\n") }
      end,
    },
  },
}
