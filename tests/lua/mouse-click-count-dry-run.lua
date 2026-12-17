local ac = require("compute")

ac.mouse_down("left", {
  click_count = 2,
})
ac.mouse_up("left", {
  click_count = 2,
})

return {
  down_method = ac.trace[1].steps[1].method,
  down_button = ac.trace[1].steps[1].params.button,
  down_click_count = ac.trace[1].steps[1].params.click_count,
  up_method = ac.trace[2].steps[1].method,
  up_button = ac.trace[2].steps[1].params.button,
  up_click_count = ac.trace[2].steps[1].params.click_count,
}
