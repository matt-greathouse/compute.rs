local ac = require("compute")

return ac.app {
  name = "unit-app",
  title = "Unit App",
  version = "1.0.0",
  commands = {
    ["echo"] = {
      description = "Echo a structured message",

      input = {
        message = { type = "string", required = true, description = "Message to echo." },
        count = { type = "integer", default = 1, minimum = 1, maximum = 5, description = "Repeat count." },
        loud = { type = "boolean", default = false, description = "Mark the response as loud." },
        api_key = { type = "string", description = "Secret test input." },
      },

      output = {
        message = { type = "string" },
        count = { type = "integer" },
        loud = { type = "boolean" },
      },

      run = function(ctx, args)
        ctx:progress({ step = "echo", count = args.count })
        return {
          message = args.message,
          count = args.count,
          loud = args.loud,
        }
      end,
    },

    ["slow"] = {
      description = "Sleep briefly for async operation tests",

      input = {
        delay = { type = "integer", default = 1, minimum = 0, maximum = 5 },
      },

      output = {
        done = { type = "boolean" },
      },

      run = function(ctx, args)
        ctx:progress({ step = "started", delay = args.delay })
        if ctx:cancelled() then
          return ac.cancelled()
        end
        if args.delay > 0 then
          for i = 1, args.delay * 10 do
            if ctx:cancelled() then return ac.cancelled() end
            ac.sleep(100)
          end
        end
        if ctx:cancelled() then
          return ac.cancelled()
        end
        ctx:progress({ step = "complete" })
        return { done = true }
      end,
    },

    ["mcp_result"] = {
      description = "Return text and structured MCP content",
      input = {},
      run = function()
        return ac.mcp.result({
          text = "MCP result ready",
          structured = {
            status = "ready",
            image = "/tmp/private-screenshot.png",
            nested = {
              __ac_image_path = "C:\\private\\screenshot.png",
              safe = "visible",
            },
          },
        })
      end,
    },

    ["fail"] = {
      description = "Raise a clean test error",

      input = {},

      output = {
        done = { type = "boolean" },
      },

      run = function()
        error("The screenshot shows a browser proxy authentication dialog, which blocks access to the LinkedIn page.", 2)
      end,
    },

  }
}
