local compute = require("compute")
-- The Rust bridge passes JSON directly. No shell, redirection or temporary batch file.
os.tmpname = function() error("unexpected temporary file") end
io.popen = function() error("unexpected shell process") end
local result = compute.batch({{method="ping"}})
assert(result.ok and result.data.results[1].data.message == "pong")
return {native=true}
