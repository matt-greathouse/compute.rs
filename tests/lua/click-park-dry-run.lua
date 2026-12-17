local ac = require("compute")
ac.click("point:12,34", {
  hover_safe = true,
  park_before_click = true,
  park_x_fraction = 0.82,
  park_y_fraction = 0.45,
  click_hold_ms = 75,
  pre_click_settle_ms = 10,
})

local params = ac.trace[1].steps[1].params
return {
  method = ac.trace[1].steps[1].method,
  target = params.target,
  hover_safe = params.hover_safe,
  park_before_click = params.park_before_click,
  park_x_fraction = params.park_x_fraction,
  park_y_fraction = params.park_y_fraction,
  click_hold_ms = params.click_hold_ms,
  pre_click_settle_ms = params.pre_click_settle_ms,
}
