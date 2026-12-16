local ac = require("compute")

local response = ac.ping()

return {
  message = response.data.message,
}
