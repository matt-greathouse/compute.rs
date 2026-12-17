local ac = require("compute")
ac.scroll_read("up", {
  at = "role:scrollarea",
  no_anchor = true,
  focus_app = "Finder",
  at_offset_x = 3,
  at_offset_y = 4,
})

local step = ac.trace[1].steps[1]
return {
  method = step.method,
  dy = step.params.dy,
  dx = step.params.dx,
  at = step.params.at,
  anchor = step.params.anchor,
  center_anchor = step.params.center_anchor,
  focus_app = step.params.focus_app,
  at_offset_x = step.params.at_offset_x,
  at_offset_y = step.params.at_offset_y,
}
