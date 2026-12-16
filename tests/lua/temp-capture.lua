local compute = require("compute")
local result = compute.batch({{method="ping",id="check"}})
assert(result.data.results[1].id == "check")
return {message = result.data.results[1].data.message}
