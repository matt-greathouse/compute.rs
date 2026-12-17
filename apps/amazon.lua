-- Built-in Amazon.com workflows. Only the paired extension reads page content.
local c = require("compute")
local origin = "https://www.amazon.com"
local function fail(code, message) error({code=code, message=message}, 0) end
local function check(ctx)
  if ctx:cancelled() then fail("operation_cancelled", "Amazon operation cancelled.") end
end
local function clean(s)
  if not s then return end
  local text = s:gsub("\194\160", " "):gsub("%s+", " "):match("^%s*(.-)%s*$")
  if text ~= "" then return text end
end
local function text(node) return node and (clean(node.text) or clean(node.label)) end
local function label(node) return node and (clean(node.label) or clean(node.text)) end
local function number(s)
  if s then return tonumber((s:gsub(",", ""):match("%d+%.?%d*"))) end
end
-- Counts such as "1.2K" are rounded. Do not report them as exact integers.
local function rating_count(node)
  local s = label(node)
  if not s then return end
  s = s:lower():gsub(",", "")
  if s:find("%d%s*[km]%f[%A]") then return end
  local count = s:match("(%d+)%s+global ratings?") or s:match("(%d+)%s+ratings?")
  if count then return tonumber(count) end
  if not s:find("out of") and not s:find("%d%.%d") then return number(s) end
end
local function price(row)
  return text(row.amount) or text(row.price)
end
local function asin(s)
  if s and #s == 10 and s:match("^%w+$") then return s:upper() end
end
local function product_id(value)
  if asin(value) then return asin(value) end
  local host, path = value:match("^https://([^/]+)(/[^?#]*)")
  if host ~= "www.amazon.com" and host ~= "amazon.com" then return end
  local id = path:match("^/dp/([^/]+)") or path:match("^/[^/]+/dp/([^/]+)")
    or path:match("^/gp/product/([^/]+)") or path:match("^/gp/aw/d/([^/]+)")
  return asin(id)
end
local function product(value)
  return product_id(value) or fail("invalid_input", "Supply a ten-character ASIN or Amazon.com product URL.")
end
local function canonical(id) return origin .. "/dp/" .. id end
local function encode(s)
  return (s:gsub("[^%w%-%._~]", function(ch) return ("%%%02X"):format(ch:byte()) end))
end
local function poll(ctx, read, timeout)
  local deadline = c.monotonic_ms() + (timeout or 6000)
  repeat
    check(ctx)
    local result = read()
    if result then return result end
    c.sleep(200)
  until c.monotonic_ms() >= deadline
end

local function verify_url(url)
  if url:sub(1,#origin+1) ~= origin .. "/" then
    fail("unexpected_site", "Stopped outside www.amazon.com.")
  end
  if url:find("/ap/signin",1,true) or url:find("/ap/claim",1,true) then
    fail("sign_in_required", "Sign in to Amazon in the selected profile and try again.")
  end
  local path = url:sub(#origin+1):match("^[^?#]+"):lower()
  if path:find("captcha",1,true) or path:match("^/checkpoint/") then
    fail("challenge_required", "Complete the Amazon verification in your browser.")
  end
end
local function open_url(ctx, path)
  check(ctx)
  ctx:progress({step="open_url"})
  local tab = c.browser.open(origin .. path, {new_window=false}).data
  if tab.dry_run then fail("dry_run", "Amazon requires live page data. No browser input was sent.") end
  verify_url(tab.url)
  tab.ctx = ctx
  return tab
end

-- Each inspection stays bound to the same profile, focused tab and document.
local function records(tab, selector, fields)
  check(tab.ctx)
  local r = c.browser.inspect("records", {
    browser=tab.browser, profile=tab.profile, target_id=tab.target_id, target_focused=true,
    target_url_prefix=origin .. "/", selector=selector, fields=fields,
  })
  if not r.ok then
    local err = r.error or {}
    local reason = type(err) == "table" and err.message or tostring(err)
    fail("inspection_failed", reason .. " Check the focused Amazon tab and reload the current compute.rs extension.")
  end
  local data, page = r.data, r.data.value
  verify_url(data.target_url)
  if data.target_id ~= tab.target_id or data.target_url ~= tab.url or
      not page.focused or page.frame or (tab.document and page.document ~= tab.document) then
    fail("target_changed", "The Amazon page changed or lost focus. Check the selected tab.")
  end
  tab.document = page.document
  tab.partial = tab.partial or page.truncated
  for _, row in ipairs(page.rows) do
    for _, node in pairs(row) do
      if node.truncated then tab.partial = true end
    end
  end
  return page.rows, page
end

local click
local can_input = false
for _, name in ipairs(c.integration_info.capabilities) do
  if name == "add_to_cart" then can_input = true end
end

local function focused_amazon(ctx, previous)
  local r = c.browser.inspect("page", {
    browser=previous and previous.browser, profile=previous and previous.profile,
    target_focused=true, target_url_prefix=origin .. "/",
  })
  if not r.ok or not r.data or r.data.dry_run then return end
  local data, page = r.data, r.data.value
  verify_url(data.target_url)
  if page.ready and page.focused and not page.frame then
    return {ctx=ctx, url=data.target_url, target_id=data.target_id, document=page.document,
      pid=data.browser_pid, browser=data.browser, profile=data.profile}
  end
end

local function arrived(tab, matches)
  local next_tab = poll(tab.ctx, function()
    local current = focused_amazon(tab.ctx, tab)
    if current and (current.document ~= tab.document or current.url ~= tab.url)
        and matches(current.url) then return current end
  end, 12000)
  if not next_tab then fail("navigation_failed", "Amazon did not open the expected page. Check the focused tab.") end
  return next_tab
end

-- Only click links whose resolved destination matches this request. Prefer the
-- product title over thumbnails, advertisements or unrelated recommendations.
local function follow(tab, selectors, matches)
  for _, selector in ipairs(selectors) do
    local links = records(tab, selector, {link=":scope"})
    if #links == 1 then
      local href = links[1].link.href
      if href and href:sub(1,#origin+1) == origin .. "/" and matches(href) then
        tab.ctx:progress({step="follow_link"})
        click(tab, selector, nil, function()
          local now = records(tab, selector, {link=":scope"})
          if #now ~= 1 or now[1].link.href ~= href then fail("link_changed", "Amazon changed the link before navigation.") end
        end)
        return arrived(tab, matches)
      end
    end
  end
end

local function query_param(url, name)
  local raw = url:match("[?&]" .. name .. "=([^&#]*)")
  if not raw then return nil end
  return (raw:gsub("%+", " "):gsub("%%(%x%x)", function(x) return string.char(tonumber(x,16)) end))
end
local function find_results(tab, input)
  local query = clean(input.query)
  local function same_query(url)
    return url:match("^https://www%.amazon%.com/s[/?]") and clean(query_param(url, "k")) == query
  end
  local function page(url) return tonumber(query_param(url, "page")) or 1 end
  if same_query(tab.url) and page(tab.url) == input.page then return tab end
  if not can_input then return end
  local box = "#twotabsearchtextbox"
  if not same_query(tab.url) then
    local controls = records(tab, box, {field=":scope"})
    if #controls ~= 1 or controls[1].field.disabled then return end
    tab.ctx:progress({step="search_box"})
    click(tab, box)
    local target = {target_id=tab.target_id, document=tab.document, selector=box}
    local function key(keys)
      check(tab.ctx)
      c.request("keyboard.press", {keys=keys, browser_target=target, focus_pid=tab.pid})
    end
    key("primary+a")
    check(tab.ctx)
    c.request("keyboard.type", {text=query, paste=false, browser_target=target, focus_pid=tab.pid})
    key("enter")
    tab = arrived(tab, same_query)
  end
  local wanted = function(url) return same_query(url) and page(url) == input.page end
  if wanted(tab.url) then return tab end
  return follow(tab, {"a.s-pagination-next", "a.s-pagination-previous",
    'a.s-pagination-item[href*="page=' .. input.page .. '&"]'}, wanted)
end
local function review_page(tab, input)
  local id = product(input.product)
  local function unfiltered(url)
    local path = url:match("^https://www%.amazon%.com/([^?#]+)")
    return path and ("/"..path.."/"):find("/product-reviews/"..id.."/",1,true)
      and not query_param(url,"filterByStar") and not query_param(url,"filterByKeyword")
  end
  local function requested(url)
    return unfiltered(url) and (tonumber(query_param(url,"pageNumber")) or 1) == input.page
  end
  local link = 'a[href*="/product-reviews/' .. id .. '"]:not([href*="filterByStar"]):not([href*="sspa_"])'
  if not unfiltered(tab.url) and can_input then
    tab = follow(tab, {link .. "[data-hook='see-all-reviews-link-foot']", "#reviews-medley-footer " .. link,
      link}, unfiltered)
  end
  if not tab or not unfiltered(tab.url) then return end
  if requested(tab.url) then return tab end
  -- The incremental layout keeps the initial URL while appending reviews.
  local modern = records(tab, "article[data-review-id]", {card=":scope"})
  if #modern > 0 then return tab end
  if can_input then
    return follow(tab, {".a-pagination .a-last " .. link, ".a-pagination .a-previous " .. link,
      '.a-pagination ' .. link .. '[href*="pageNumber=' .. input.page .. '"]'}, requested)
  end
end
local function open(ctx, path, step, input)
  check(ctx)
  ctx:progress({step=step})
  local tab = focused_amazon(ctx)
  if not tab and can_input and c.integration_info.browser then
    -- The caller may be in another desktop application.
    local focus = c.request("integration.invoke", {app=c.integration_info.browser, action="focus"}, {allow_error=true})
    if focus.ok then tab = focused_amazon(ctx) end
  end
  if step == "search" and (tab or can_input) then
    tab = tab or open_url(ctx, "/")
    local results = find_results(tab, input)
    if results then return results end
  elseif tab then
    local matches, selectors
    if step == "product" then
      local id = product_id(origin .. path)
      matches = function(url) return product_id(url) == id end
      local a = 'a[href*="/dp/' .. id .. '"]'
      selectors = {"h2 " .. a .. ", " .. a .. ":has(h2)", a .. ":has(img)", a,
        'a[href*="/gp/product/' .. id .. '"]'}
    elseif step == "cart" then
      matches = function(url) return url:match("^https://www%.amazon%.com/gp/cart/view%.html") or url:match("^https://www%.amazon%.com/cart[/?]") end
      selectors = {"a#nav-cart", "a[href*='/gp/cart/view.html']"}
    elseif step == "reviews" then
      return review_page(tab, input) or open_url(ctx, path)
    end
    if matches and matches(tab.url) then return tab end
    if can_input and selectors then
      local followed = follow(tab, selectors, matches)
      if followed then
        if step == "cart" and followed.target_id == tab.target_id then followed.previous_url = tab.url end
        return followed
      end
    end
  end
  return open_url(ctx, path)
end

local function ready(tab, fields, loaded)
  fields.challenge = "#captchacharacters, form[action*='validateCaptcha'], #cvf-page-content"
  fields.login = "#ap_email, #ap_password, #authportal-main-section"
  fields.missing = "#error-page, #page-not-found"
  local row = poll(tab.ctx, function()
    local rows = records(tab, "body", fields)
    local r = rows[1]
    if r and (r.challenge or r.login or r.missing or r.empty or loaded(r)) then return r end
  end)
  if not row then fail("unsupported_layout", "Amazon did not show the expected page. Check for a prompt or changed layout.") end
  if row.challenge then fail("challenge_required", "Complete the Amazon verification in your browser.") end
  if row.login then fail("sign_in_required", "Sign in to Amazon in the selected profile and try again.") end
  if row.missing then fail("unavailable", "Amazon could not display this page.") end
  return row
end

local function item(row)
  local id = asin(row.card and row.card.asin) or (row.link and product_id(row.link.href or ""))
  if not id then return end
  return {asin=id, url=canonical(id), title=text(row.title) or text(row.link),
    price=price(row), image=row.image and row.image.src,
    rating=number(label(row.stars)), rating_count=rating_count(row.ratings)}
end
local search_card = '[data-component-type="s-search-result"][data-asin]:not([data-asin=""])'
local function search(ctx, input)
  local query = clean(input.query)
  if not query or #query > 500 then fail("invalid_input", "Enter a search query of 1 to 500 bytes.") end
  local tab = open(ctx, "/s?k=" .. encode(query) .. "&page=" .. input.page, "search", input)
  local state = ready(tab, {
    results=search_card .. " h2", empty=".s-no-results, [data-component-type='s-no-results']",
    next="a.s-pagination-next:not(.s-pagination-disabled)", current=".s-pagination-selected",
  }, function(r) return r.results end)
  if state.current and number(text(state.current)) ~= input.page then
    fail("page_unavailable", "Amazon did not return the requested search page.")
  end
  local rows = records(tab, search_card, {
    card=":scope", title="h2", link="h2 a[href], a:has(h2)", image="img.s-image",
    amount=".a-price:not(.a-text-price) .a-offscreen", price=".a-price:not(.a-text-price)",
    stars="[aria-label*='out of 5'], i.a-icon-star-small", ratings="[aria-label*='ratings'], [aria-label*='reviews'], a[href*='customerReviews'] span.a-size-base",
    prime="i.a-icon-prime, [aria-label='Prime']", sponsored=".puis-sponsored-label-text, .s-sponsored-label-info-icon, [aria-label='Sponsored']",
  })
  local items, seen, more = c.json.array(), {}, false
  for _, row in ipairs(rows) do
    local entry = item(row)
    if not entry or not entry.title then tab.partial = true
    elseif not seen[entry.asin] then
      if #items == input.limit then more = true; break end
      seen[entry.asin] = true
      entry.prime, entry.sponsored = row.prime ~= nil, row.sponsored ~= nil
      items[#items+1] = entry
    end
  end
  if #items == 0 and not state.empty then fail("unsupported_layout", "No identifiable Amazon search results.") end
  return {items=items, page=input.page, has_next=state.next ~= nil, partial=tab.partial or more}
end

local function product_page(ctx, id)
  local tab = open(ctx, "/dp/" .. id, "product")
  local row = ready(tab, {
    title="#productTitle, #title #ebooksProductTitle", brand="#bylineInfo, [id*='byline' i]",
    amount="#corePriceDisplay_desktop_feature_div .priceToPay .a-offscreen, #corePrice_feature_div .a-price:not(.a-text-price) .a-offscreen",
    price="#corePriceDisplay_desktop_feature_div .priceToPay, #corePrice_feature_div .a-price:not(.a-text-price), #priceblock_ourprice, #priceblock_dealprice",
    availability="#availability, #outOfStock", seller="#sellerProfileTriggerId, #merchant-info, #tabular-buybox-truncate-1",
    delivery="#mir-layout-DELIVERY_BLOCK-slot-PRIMARY_DELIVERY_MESSAGE_LARGE, #deliveryBlockMessage, #delivery-message",
    description="#productDescription", stars="#acrPopover, #averageCustomerReviews .a-icon-star",
    ratings="#acrCustomerReviewText", image="#landingImage, #imgBlkFront",
  }, function(r) return r.title end)
  if product_id(tab.url) ~= id then fail("variant_mismatch", "Amazon redirected to a different product. Use the exact variant ASIN.") end
  if not text(row.title) then fail("unavailable", "This product is unavailable.") end
  return tab, row
end
local function details(ctx, input)
  local id = product(input.product)
  local tab, row = product_page(ctx, id)
  row.card = {asin=id}
  local out = item(row)
  out.brand, out.description = text(row.brand), text(row.description)
  if out.brand then out.brand = out.brand:match("^Visit the (.-) Store$") or out.brand:gsub("^Brand:%s*", "") end
  out.availability, out.seller, out.delivery = text(row.availability), text(row.seller), text(row.delivery)
  out.features, out.images, out.variations, out.specifications = c.json.array(), c.json.array(), c.json.array(), c.json.array()
  for _, r in ipairs(records(tab, "#feature-bullets li:not(.aok-hidden) .a-list-item, #productFactsDesktopExpander li", {feature=":scope"})) do
    if text(r.feature) then table.insert(out.features, text(r.feature)) end
  end
  local seen = {}
  for _, r in ipairs(records(tab, "#landingImage, #imgBlkFront, #altImages li.imageThumbnail img", {image=":scope"})) do
    local src = r.image.src
    if src and not seen[src] then seen[src]=true; table.insert(out.images, src) end
  end
  for _, r in ipairs(records(tab, "#productDetails_techSpec_section_1 tr, #productDetails_detailBullets_sections1 tr, #productOverview_feature_div tr, #detailBullets_feature_div li", {
    key="th, td:first-child, .a-list-item > span:first-child", value="td:last-child, .a-list-item > span:nth-child(2)",
  })) do
    if text(r.key) and text(r.value) then
      table.insert(out.specifications, {name=text(r.key):gsub("%s*:%s*$", ""), value=text(r.value)})
    end
  end
  for _, r in ipairs(records(tab, "#twister li, [id^='inline-twister-row-'] li, #twister .selection, [id^='inline-twister-row-'] .selection", {
    option=":scope", image="img", link="a[href]", chosen=".a-button-selected, [aria-checked=true]",
  })) do
    local name = label(r.image) or label(r.option)
    local variant = asin(r.option.asin) or (r.link and product_id(r.link.href or ""))
    if name then table.insert(out.variations, {name=name, asin=variant, url=variant and canonical(variant),
      selected=r.option.selected or r.chosen ~= nil or variant == id}) end
  end
  out.partial = tab.partial or not (out.price or out.availability)
  return out
end

local review_card = "[data-hook='review'], article[data-review-id]"
local more_reviews = "button[data-testid*='more' i]:not(:disabled)"
local function review_rows(tab)
  return records(tab, review_card, {
    title="[data-hook='review-title'], [data-testid*='title' i]",
    body="[data-hook='review-body'], [data-testid*='body' i]",
    date="[data-hook='review-date'], [data-testid*='date' i]",
    verified="[data-hook='avp-badge'], [data-testid*='verified' i]",
    stars="[data-hook='review-star-rating'], [data-hook='cmps-review-star-rating'], [aria-label*='out of 5 stars' i]",
  })
end
local function has_more(tab)
  local rows = records(tab, more_reviews, {button=":scope"})
  return #rows == 1 and text(rows[1].button) == "Load more reviews"
end
local function reviews(ctx, input)
  local id = product(input.product)
  local tab = open(ctx, "/product-reviews/" .. id .. "/?pageNumber=" .. input.page, "reviews", input)
  local state = ready(tab, {
    entry="[data-hook='review-body'], article[data-review-id] [data-testid*='body' i]",
    modern="article[data-review-id]", empty="#noReviews, [data-hook='no-reviews'], #no-reviews",
    stars="[data-hook='rating-out-of-text'], #acrPopover, [aria-label*='out of 5 stars,' i]",
    ratings="[data-hook='total-review-count'], #acrCustomerReviewText, [aria-label*='out of 5 stars,' i]",
    next=".a-pagination .a-last:not(.a-disabled) a",
    current=".a-pagination .a-selected",
  }, function(r) return r.entry or rating_count(r.ratings) == 0 end)
  local path = tab.url:match("^https://www%.amazon%.com/([^?#]+)")
  if not path or not ("/"..path.."/"):find("/product-reviews/"..id.."/",1,true)
      or (state.current and number(text(state.current)) ~= input.page)
      or (input.page > 1 and not state.modern and not state.current and tonumber(tab.url:match("[?&]pageNumber=(%d+)")) ~= input.page) then
    fail("reviews_unavailable", "Amazon did not return the requested review page.")
  end
  local breakdown, entries = c.json.array(), c.json.array()
  for _, r in ipairs(records(tab, "#histogramTable tr, #histogramTable li, #histogramTable > ul > a, [aria-label*='star' i][aria-label*='represent' i]", {
    bar=":scope", link="a[aria-label]", percent=".a-text-right, .a-color-secondary",
  })) do
    local description = label(r.link) or label(r.bar)
    local stars = description and tonumber(description:match("([1-5])%s*star"))
    local percent = description and tonumber(description:match("(%d+)%%") or description:match("(%d+) percent"))
    percent = percent or number(text(r.percent))
    if stars and percent then table.insert(breakdown, {stars=stars, percent=percent}) end
  end
  local rows, first = review_rows(tab), 1
  local last = #rows
  local next_page = state.next ~= nil
  if state.modern and not state.current then
    -- Amazon appends up to ten cards per click. Reuse already loaded groups.
    first = (input.page - 1) * 10 + 1
    while #rows < first and input.page > 1 do
      if #rows >= 100 or not has_more(tab) then
        fail("reviews_unavailable", "Amazon has no further reviews accessible on this page.")
      end
      if not can_input then fail("reviews_unavailable", "Allow the browser executable to load more reviews.") end
      local previous = #rows
      ctx:progress({step="load_reviews", page=math.floor(previous / 10)+1})
      click(tab, more_reviews, "Load more reviews")
      rows = poll(ctx, function()
        local updated = review_rows(tab)
        if #updated > previous and text(updated[#updated].body) then return updated end
      end, 10000)
      if not rows then fail("reviews_unavailable", "Amazon did not load another group of reviews.") end
    end
    last = math.min(first + 9, #rows)
    next_page = #rows > last or (#rows < 100 and has_more(tab))
  end
  for index = first, last do
    local r = rows[index]
    if #entries == input.limit then tab.partial=true; break end
    if text(r.body) then
      local title = text(r.title)
      table.insert(entries, {title=title and title:gsub("^%d%.?%d* out of 5 stars%s*", ""),
        body=text(r.body), date=text(r.date), rating=number(label(r.stars)), verified_purchase=r.verified ~= nil})
    else tab.partial = true end
  end
  if #entries == 0 and not state.empty and rating_count(state.ratings) ~= 0 then
    fail("reviews_unavailable", "Amazon did not show individual reviews for this item.")
  end
  return {asin=id, rating=number(label(state.stars)), rating_count=rating_count(state.ratings), breakdown=breakdown,
    reviews=entries, page=input.page, has_next=next_page, partial=tab.partial or #breakdown ~= 5 or not state.stars}
end

local cart_card = "#sc-active-cart .sc-list-item[data-asin], #sc-active-cart [data-itemtype='active'][data-asin]"
local function cart(ctx)
  local tab = open(ctx, "/gp/cart/view.html", "cart")
  local state = ready(tab, {
    empty="#sc-empty-cart, .sc-your-amazon-cart-is-empty, #sc-active-cart .sc-empty-cart",
    subtotal="#sc-subtotal-amount-activecart, #sc-subtotal-amount-buybox",
    count="#sc-subtotal-label-activecart, #sc-subtotal-label-buybox",
    entry=cart_card,
  }, function(r) return r.entry or number(text(r.count)) == 0 end)
  local rows = records(tab, cart_card, {
    card=":scope", title=".sc-product-title-inner, .sc-product-title", link="a.sc-product-link",
    price=".sc-product-price, .sc-price", image=".sc-product-image",
    qty="[data-a-selector='value'], .sc-quantity-stepper-value, .sc-quantity-label .a-dropdown-prompt, select[name='quantity'], .sc-action-quantity .a-dropdown-prompt",
  })
  local items, total = c.json.array(), 0
  for _, r in ipairs(rows) do
    local entry = item(r)
    if entry then
      local value = text(r.qty)
      entry.quantity = value and tonumber(value:match("^%d+$"))
      if not entry.quantity then tab.partial = true end
      total = total + (entry.quantity or 0)
      items[#items+1] = entry
    else tab.partial = true end
  end
  if #items == 0 and not state.empty and number(text(state.count)) ~= 0 then
    fail("cart_unavailable", "Could not verify the active Amazon cart.")
  end
  local count = number(text(state.count))
  return {items=items, item_count=count or total, subtotal=text(state.subtotal),
    partial=tab.partial or (count ~= nil and count ~= total) or (not state.empty and not count)}, tab
end
local function cart_quantity(ctx, id)
  local snapshot, tab = cart(ctx)
  if snapshot.partial then fail("cart_incomplete", "Could not verify every active cart quantity.") end
  local quantity = 0
  for _, entry in ipairs(snapshot.items) do
    if entry.asin == id then quantity = quantity + entry.quantity end
  end
  return quantity, tab
end

-- Resolve the control again after scrolling. The runtime checks the actual
-- hit against this selector and document during native mouse delivery.
click = function(tab, selector, expected, before_click)
  for _ = 1, 8 do
    local rows, page = records(tab, selector, {control=":scope"})
    local node = rows[1] and rows[1].control
    if #rows ~= 1 or node.disabled or (expected and text(node) ~= tostring(expected)) then
      fail("control_changed", "The requested Amazon control is missing, disabled or ambiguous.")
    end
    local box, screen = node.rect, node.screen_rect
    if type(screen) ~= "table" then fail("unverified_target", "Cannot verify the screen position in this browser.") end
    local cy = box.y + box.height / 2
    local x, y = screen.x + screen.width / 2, screen.y + screen.height / 2
    local target = {target_id=tab.target_id, document=tab.document}
    check(tab.ctx)
    if cy > 0 and cy < page.height then
      if before_click then before_click() end
      check(tab.ctx)
      target.selector = selector
      c.request("mouse.click", {x=math.floor(x), y=math.floor(y), button="left", humanize=true, steps=10,
        focus_pid=tab.pid, browser_target=target})
      return
    end
    local middle = y + (page.height / 2 - cy) * screen.height / box.height
    local delta = math.min(1800, math.max(240, math.floor(math.abs(cy - page.height / 2))))
    c.request("mouse.scroll", {x=math.floor(x), y=math.floor(middle), dy=cy < 0 and delta or -delta,
      focus_pid=tab.pid, browser_target=target, humanize=true, steps=8, max_gesture_delta=360})
    -- A single wheel event can keep moving the page after native input returns.
    -- Wait for consecutive stable measurements before using screen coordinates.
    local previous
    local settled = poll(tab.ctx, function()
      local moved = records(tab, selector, {control=":scope"})
      local y_now = moved[1] and moved[1].control.rect.y
      local stable = y_now and y_now ~= box.y and y_now == previous
      previous = y_now
      return stable
    end, 2000)
    if not settled then fail("unverified_target", "Amazon did not finish scrolling to the control.") end
  end
  fail("unverified_target", "Cannot bring the Amazon control into view.")
end
local quantity_button = "#selectQuantity .a-button-dropdown, #quantityDropdownStyle .a-button-dropdown"
local function offer(tab, button)
  local rows = records(tab, "body", {
    add=button, quantity="#selectQuantity .a-dropdown-prompt, #quantityDropdownStyle .a-dropdown-prompt, #quantity",
    subscription="#snsAccordionRowMid.a-accordion-active, #snsAccordionRowMid .a-accordion-active, #snsAccordionRowMid:has(input:checked), #snsAccordionRowMiddle:has(input:checked), #snsAccordionRowMiddle.a-accordion-active",
    recurring="#snsAccordionRowMid, #snsAccordionRowMiddle, #sns-base-price",
    one_time="#oneTimePurchase.a-accordion-active, #oneTimePurchase:has(input:checked), #oneTimePurchase .a-accordion-active, #oneTimePurchase:has([aria-checked=true])",
    unavailable="#outOfStock", ambiguous="#variation_size_name .a-color-error, #variation_color_name .a-color-error",
  })
  local row = rows[1] or {}
  if not row.add or row.add.disabled or row.subscription or (row.recurring and not row.one_time) or row.unavailable or row.ambiguous then
    fail("offer_unavailable", "No verified one-time offer for that variant. Check availability and use the exact variant ASIN.")
  end
  if row.quantity then return number(text(row.quantity)) end
  return 1
end
local function add(ctx, input)
  local id, qty = product(input.product), input.quantity
  local before, basket = cart_quantity(ctx, id)
  -- Go back only after our own same-tab cart link. Bind the shortcut to the
  -- cart document and verify the original URL before looking for the offer.
  local previous = basket.previous_url
  if previous and c.integration_info.back_keys and (product_id(previous) == id
      or (before == 0 and previous:match("^https://www%.amazon%.com/s[/?]"))) then
    check(ctx)
    ctx:progress({step="back_to_product"})
    c.request("keyboard.press", {keys=c.integration_info.back_keys, focus_pid=basket.pid,
      browser_target={target_id=basket.target_id, document=basket.document}})
    local returned = arrived(basket, function(url) return url == previous end)
    if returned.target_id ~= basket.target_id then fail("target_changed", "Amazon changed tabs.") end
  end
  local tab, row = product_page(ctx, id)
  -- Use a form constraint to verify the selected variant without reading hidden fields.
  local button = ('form:has(input[name="ASIN"][value="%s"]) #add-to-cart-button:not(:disabled)'):format(id)
  local current = offer(tab, button)
  if current ~= qty then
    click(tab, quantity_button)
    local option = "#quantity_" .. (qty-1)
    if not poll(ctx, function()
      local rows = records(tab, option, {choice=":scope"})
      return rows[1] and text(rows[1].choice) == tostring(qty)
    end) then fail("quantity_unavailable", "Amazon does not offer this quantity in the visible menu.") end
    click(tab, option, qty)
    if not poll(ctx, function() return offer(tab, button) == qty end) then
      fail("quantity_unavailable", "Could not verify the selected quantity.")
    end
  end
  ctx:progress({step="add_to_cart", asin=id, quantity=qty})
  click(tab, button, nil, function()
    if offer(tab, button) ~= qty then fail("offer_changed", "Quantity changed before adding.") end
  end)
  -- Never retry a click. A confirmation message alone is not proof of quantity.
  local ok, after = pcall(function()
    poll(ctx, function()
      local r = c.browser.inspect("page", {target_id=tab.target_id, target_focused=true,
        browser=tab.browser, profile=tab.profile, target_url_prefix=origin .. "/"})
      if not r.ok then return end
      local page = r.data.value
      if not page.focused or not page.ready then return end
      verify_url(r.data.target_url)
      if r.data.target_url ~= tab.url or page.document ~= tab.document then return true end
      local rows = records(tab, "#attach-added-to-cart-message, #sw-atc-confirmation, #NATC_SMART_WAGON_CONF_MSG_SUCCESS, #huc-v2-order-row-confirm-text", {status=":scope"})
      return rows[1]
    end, 5000)
    local active = c.browser.inspect("focus", {target_id=tab.target_id, target_focused=true, target_url_prefix=origin .. "/"})
    if not active.ok or active.data.value ~= true then fail("target_changed", "Amazon lost focus.") end
    return cart_quantity(ctx, id)
  end)
  check(ctx)
  if not ok or after ~= before + qty then
    fail("cart_unverified", "Add to Cart was clicked once. Check the cart before trying again. The quantity change could not be verified.")
  end
  return {asin=id, url=canonical(id), title=text(row.title), quantity_added=qty, cart_quantity=after}
end

local str, num, int, bool = {type="string"}, {type="number"}, {type="integer"}, {type="boolean"}
local function list(properties)
  return {type="array", items={type="object", properties=properties, additionalProperties=false}}
end
local product_input = c.string({description="Exact ASIN or HTTPS Amazon.com product URL."})
local page_input = {type="integer", minimum=1, maximum=1000, default=1}
local commands = {
  search={
    description="Search Amazon.com in the preferred browser. Returns products from one results page.",
    input={query=c.string(), page=page_input, limit={type="integer", minimum=1, maximum=100, default=20}},
    output={page=int, has_next=bool, partial=bool, items=list({asin=str, title=str, url=str, image=str, price=str,
      rating=num, rating_count=int, prime=bool, sponsored=bool})},
    run=search,
  },
  get_product={
    description="Read Amazon.com product details, pricing, seller, features and visible variants.",
    input={product=product_input},
    output={asin=str, url=str, title=str, brand=str, image=str, price=str, rating=num, rating_count=int,
      availability=str, delivery=str, seller=str, description=str, partial=bool,
      features={type="array", items=str}, images={type="array", items=str},
      specifications=list({name=str, value=str}), variations=list({name=str, asin=str, url=str, selected=bool})},
    run=details,
  },
  get_reviews={
    description="Read an Amazon.com review page and rating breakdown where available.",
    input={product=product_input, page=page_input, limit={type="integer", minimum=1, maximum=100, default=10}},
    output={asin=str, page=int, has_next=bool, partial=bool, rating=num, rating_count=int,
      breakdown=list({stars=int, percent=num}), reviews=list({title=str, body=str, date=str, rating=num, verified_purchase=bool})},
    run=reviews,
  },
  view_cart={
    description="Read the active Amazon.com cart, excluding saved items.",
    input={}, output={item_count=int, subtotal=str, partial=bool,
      items=list({asin=str, title=str, url=str, image=str, price=str, quantity=int})},
    run=function(ctx) return (cart(ctx)) end,
  },
}
for _, name in ipairs(c.integration_info.capabilities) do
  if name == "add_to_cart" then
    commands.add_to_cart = {
      description="Add the requested quantity of an exact Amazon.com variant directly to the cart. Never checks out. Check the cart before retrying a failed add.",
      input={product=product_input, quantity=c.integer({minimum=1, maximum=99})},
      output={asin=str, url=str, title=str, quantity_added=int, cart_quantity=int},
      run=add,
    }
  end
end
return c.app {name="amazon", title="Amazon.com", version="1.0.0", commands=commands}
