local c = require("compute")
c.mouse.click { target = "@e1", button = "right", click_count = 2 }
c.keyboard.type { text = "Café" }
c.keyboard.press { keys = { "Ctrl", "S" } }
c.screen.capture { max_dimension = 800 }
c.app.launch { name = "Notepad" }
c.window.activate { id = "42" }
c.clipboard.write { text = "Hello" }
c.target.get { target = "@e1", field = "name" }
c.target.find { query = "Hello" }
c.observe.events { limit = 3 }
c.image.info { path = "test.png" }
c.browser.open { url = "https://example.test" }
return { calls = #c.trace }
