-- Run in a dry-run worker. All page data and input stay in memory.
local c = require("compute")
c.integration_info = {capabilities={"search","get_product","get_reviews","view_cart","add_to_cart"}}
local commands = dofile("apps/amazon.lua").commands
local id = "B000000001"
local url = "https://www.amazon.com/dp/" .. id
local ctx = {progress=function() end, cancelled=function() return false end}
local function run(name, args)
  local cmd = commands[name]
  local out = cmd.run(ctx, args)
  local ok, reason = __validate({type="object", properties=cmd.output, additionalProperties=false}, out, "result", false)
  assert(ok, reason)
  return out
end
local function expect(code, name, args)
  local ok, err = pcall(run, name, args)
  assert(not ok and type(err) == "table" and err.code == code, tostring(err.message or err))
end
local function node(text) return {text=text} end
local mode, current, tab, clicks, qty, scrolls, clock = "", "", 0, 0, 1, 0, 0
local loaded, measurements = false, 0
c.monotonic_ms = function() return clock end
c.sleep = function(ms) clock = clock + ms end
c.browser.open = function(link, opts)
  assert(not opts.browser and not opts.profile and opts.new_window == false)
  tab = tab + 1
  current = link
  if mode == "redirect" then current = "https://www.amazon.com.evil.invalid/" end
  if mode == "login" then current = "https://www.amazon.com/ap/signin" end
  if mode == "checkpoint" then current = "https://www.amazon.com/checkpoint/continue" end
  if mode == "variant" then current = "https://www.amazon.com/dp/B000000002" end
  return {data={url=current, browser="zen", profile="personal", target_id=tostring(tab), pid=1}}
end
local function fixture(sel, f)
  if mode == "incremental" then
    if f.entry then
      local summary={label="4.7 out of 5 stars, 12,160 ratings"}
      return {{modern={}, entry={}, stars=summary, ratings=summary}}
    elseif f.button then
      return loaded and {} or {{button=node("Load more reviews")}}
    elseif f.control then
      local box={x=12,y=260,width=120,height=30}
      return {{control={text="Load more reviews",rect=box,screen_rect=box}}}
    elseif f.verified then
      local cards={}
      for i=1,10 do cards[i]={title=node("First"),body=node("Group one")} end
      if loaded then cards[11]={title=node("Second"),body=node("Group two")} end
      return cards
    end
  end
  if mode == "captcha" then return {{challenge=node("Verify")}} end
  if f.results then return {{results=node("Results"), next={}}} end
  if f.sponsored then
    return {
      {card={asin=id}, title=node("Clock"), price=node("$19.99"), stars={label="4.7 out of 5 stars"}, ratings=node("1,240"), prime={}},
      {link={href=url}, title=node("Duplicate")},
      {link={href="https://www.amazon.com/dp/B000000002"}, title=node("Watch"), sponsored={}, ratings=node("1.2K")},
    }
  end
  if f.brand then return {{title=node("Clock"), price=node("$19.99"), seller=node("Example")}} end
  if f.feature then return {{feature=node("Silent")}} end
  if f.key then return {{key=node("Material"), value=node("Steel")}} end
  if f.option then return {{option={asin=id, text="Blue"}}} end
  if f.bar then
    local bars = {}
    for i=1,5 do bars[i]={bar={label=i.." star 20%"}} end
    bars[5] = {link={label="20 percent of reviews have 5 stars"}}
    return bars
  end
  if f.stars and f.entry then return {{entry={}, stars=node("4.2 out of 5"), ratings=node("2,345 ratings"), current=node("2")}} end
  if f.verified then return {{title=node("5.0 out of 5 stars Useful"), body=node(string.rep("Great ", 150)), verified={}, stars=node("5.0")}} end
  if f.subtotal then
    if mode == "empty" then return {{empty={}}} end
    if mode == "partial" then return {{entry={}, count=node("Subtotal (40 items)")}} end
    return {{entry={}, count=node("Subtotal ("..(3+clicks*qty).." items)")}}
  end
  if f.qty and mode ~= "empty" then
    local count = mode == "unverified" and 3 or 3+clicks*qty
    return {{card={asin=id}, title=node("Clock"), qty=node(tostring(count))}}
  end
  if f.add then
    assert(f.add:find(id, 1, true))
    return {{add=mode~="unavailable" and {} or nil, quantity=node(tostring(qty)), subscription=mode=="subscription" and {} or nil}}
  end
  if f.choice then return {{choice=node("2")}} end
  if f.control then
    if scrolls > 0 then measurements=measurements+1 end
    local rect = {x=100, y=scrolls == 0 and 900 or (measurements == 1 and 360 or 100), width=120, height=40}
    return {{control={text="2", rect=rect, screen_rect=rect}}}
  end
  return {}
end
c.browser.inspect = function(op, p)
  if not p.target_id then return {ok=false} end
  assert(p.target_focused and p.target_id == tostring(tab))
  local page = {document="doc", focused=mode~="blur", ready=true, height=650}
  if op == "focus" then page=true
  elseif op == "page" then page.document="after"
  else
    assert(op=="records" and p.browser=="zen" and p.profile=="personal")
    page.rows=fixture(p.selector, p.fields)
  end
  return {ok=true, data={value=page, target_id=p.target_id, target_url=current}}
end
c.request = function(method, p)
  assert(p.humanize and not p.instant)
  assert(p.browser_target.document=="doc" and p.browser_target.target_id==tostring(tab))
  if method=="mouse.scroll" then scrolls=scrolls+1; return end
  assert(method=="mouse.click" and p.focus_pid == 1)
  if mode ~= "incremental" then assert(measurements >= 3 and p.y == 120) end
  local sel = p.browser_target.selector
  if sel:find("button[data-testid",1,true) then loaded=true
  elseif sel:find("add-to-cart-button", 1, true) then clicks=clicks+1
  elseif sel=="#quantity_1" then qty=2
  else assert(sel:find("quantityDropdownStyle",1,true)) end
end
expect("invalid_input","get_product",{product="https://amazon.com.evil.invalid/dp/"..id})
expect("invalid_input","search",{query=" "})
assert(tab==0)
local results = run("search", {query="red & blue",page=1,limit=20})
assert(current=="https://www.amazon.com/s?k=red%20%26%20blue&page=1")
assert(#results.items==2 and results.has_next and results.items[1].rating_count==1240 and results.items[2].sponsored)
assert(results.items[2].rating_count==nil)
local item = run("get_product",{product=url.."?ref=x"})
assert(current==url and item.features[1]=="Silent" and item.variations[1].selected and item.specifications[1].value=="Steel")
local reviews = run("get_reviews",{product=id,page=2,limit=10})
assert(#reviews.breakdown==5 and reviews.rating_count==2345 and reviews.reviews[1].verified_purchase)
assert(reviews.breakdown[5].percent == 20)
assert(#reviews.reviews[1].body>240 and reviews.reviews[1].title=="Useful")
mode="incremental"
local next_group=run("get_reviews",{product=id,page=2,limit=10})
assert(#next_group.reviews==1 and next_group.reviews[1].title=="Second")
assert(not next_group.has_next and next_group.rating_count==12160)
mode="empty"
assert(run("view_cart",{}).item_count==0)
for behavior,code in pairs({redirect="unexpected_site", captcha="challenge_required", checkpoint="challenge_required", login="sign_in_required", variant="variant_mismatch", blur="target_changed"}) do
  mode=behavior
  expect(code,"get_product",{product=id})
end
mode="subscription"
expect("offer_unavailable","add_to_cart",{product=id,quantity=1})
mode="unavailable"
expect("offer_unavailable","add_to_cart",{product=id,quantity=1})
mode="partial"
expect("cart_incomplete","add_to_cart",{product=id,quantity=1})
assert(clicks==0)
mode=""
local added = run("add_to_cart",{product=id,quantity=2})
assert(added.quantity_added==2 and added.cart_quantity==5 and clicks==1 and scrolls==1)
mode="unverified"
clicks=0
expect("cart_unverified","add_to_cart",{product=id,quantity=2})
assert(clicks==1)
ctx.cancelled=function() return true end
expect("operation_cancelled","add_to_cart",{product=id,quantity=2})
assert(clicks==1)

-- The app can perform a search and follow its product link in the same tab.
ctx.cancelled=function() return false end
mode="links"
current="https://www.amazon.com/"
local calls={}
local rect={x=20,y=145,width=260,height=40}
local function control(href)
  return {rect=rect,screen_rect=rect,href=href}
end
c.browser.open=function() error("Unexpected address-bar navigation") end
c.browser.inspect=function(op,p)
  local page={document=current,focused=true,ready=true,height=750}
  if op=="focus" then page=true end
  if op=="records" then
    local f=p.fields
    if p.selector=="article[data-review-id]" then page.rows={{card=control()}}
    elseif f.field then page.rows={{field=control()}}
    elseif f.control then page.rows={{control=control()}}
    elseif f.link and not f.card and p.selector:find("h2 ",1,true) then page.rows={{link=control(url)}}
    elseif f.link and p.selector=="a#nav-cart" then page.rows={{link=control("https://www.amazon.com/gp/cart/view.html")}}
    elseif f.link and p.selector:find("see-all-reviews",1,true) then
      page.rows={{link=control("https://www.amazon.com/product-reviews/"..id.."/")}}
    else page.rows=fixture(p.selector,f) end
  end
  return {ok=true,data={target_id="one",target_url=current,browser="zen",profile="personal",value=page}}
end
c.request=function(method,p)
  assert(p.browser_target.target_id=="one" and p.browser_target.document==current)
  calls[#calls+1]=p.keys or p.text or method
  if method=="keyboard.type" then assert(not p.paste) end
  if p.keys=="alt+left" then
    assert(current=="https://www.amazon.com/gp/cart/view.html")
    current=url
    return
  end
  if p.browser_target.selector:find("add-to-cart-button",1,true) then
    assert(current==url)
    clicks=clicks+1
    current="https://www.amazon.com/gp/confirmation"
  end
  if p.keys=="enter" then current="https://www.amazon.com/s?k=red+%26+blue" end
  if method=="mouse.click" and p.browser_target.selector:find("h2 ",1,true) then current=url end
  if p.browser_target.selector:find("see-all-reviews",1,true) then current="https://www.amazon.com/product-reviews/"..id.."/" end
  if p.browser_target.selector=="a#nav-cart" then current="https://www.amazon.com/gp/cart/view.html" end
end
run("search",{query="red & blue",page=1,limit=20})
run("get_product",{product=id})
run("get_product",{product=id})
assert(table.concat(calls,",")=="mouse.click,primary+a,red & blue,enter,mouse.click")
mode="incremental"
local reused=run("get_reviews",{product=id,page=2,limit=10})
assert(#reused.reviews==1 and reused.reviews[1].title=="Second")
local first=run("get_reviews",{product=id,page=1,limit=20})
assert(#first.reviews==10 and first.has_next)
mode="empty"
assert(run("view_cart",{}).item_count==0)
assert(#calls==7)
mode="links"
c.integration_info.back_keys="alt+left"
current=url
clicks=0
local confirmed=run("add_to_cart",{product=id,quantity=2})
assert(confirmed.cart_quantity==5 and clicks==1)
assert(table.concat(calls,",",8)=="mouse.click,alt+left,mouse.click,mouse.click")
current="https://www.amazon.com/checkpoint/continue"
expect("challenge_required","search",{query="red & blue",page=1,limit=20})
assert(#calls==11)
current="https://www.amazon.com/s?k=red+%26+blue"
local inspect=c.browser.inspect
local reads=0
c.browser.inspect=function(op,p)
  local r=inspect(op,p)
  if op=="records" and p.fields.link and p.selector:find("h2 ",1,true) then
    reads=reads+1
    if reads>1 then r.data.value.rows[1].link.href="https://www.amazon.com/dp/B000000002" end
  end
  return r
end
expect("link_changed","get_product",{product=id})
assert(#calls==11)
return {verified=true}
