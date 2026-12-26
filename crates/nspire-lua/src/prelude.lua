-- TI's API in Lua over the host's own calls: `emit` tells the app something, `ask` waits for its answer, `op`
-- records a drawing call. Argument errors use TI's words and name the script's line. The table at the end holds what
-- the host calls.
local emit, ask, op, to_text, from_text, clean, uchar, load_text, new_physics = ...
local type, tostring, tonumber, error, pairs, ipairs, unpack, select, setmetatable, newproxy =
  type, tostring, tonumber, error, pairs, ipairs, unpack, select, setmetatable, newproxy
local floor, ceil, abs, max, min, sin, cos, rad =
  math.floor, math.ceil, math.abs, math.max, math.min, math.sin, math.cos, math.rad
local find, sub, gsub, byte, lower, gmatch, format, concat = string.find, string.sub, string.gsub, string.byte,
  string.lower, string.gmatch, string.format, table.concat
local rawpcall, rawxpcall = pcall, xpcall

local host = {}
local none = function() end
local level = 2.7
local width, height = 0, 0

-- An error at the line of the script that made the call.
local function fault(why)
  for level = 3, 12 do
    local _, message = rawpcall(error, why, level)
    if find(message, '^script:%d') then error(message, 0) end
  end
  error(why, 0)
end
local function bad(n, name, why) fault("bad argument #" .. n .. " to '" .. name .. "' (" .. why .. ")") end
local function want(v, kind, n, name)
  if type(v) == kind then return v end
  if kind == 'string' and type(v) == 'number' then return tostring(v) end
  if kind == 'number' and tonumber(v) then return tonumber(v) end
  fault("bad argument #" .. n .. " to '" .. name .. "' (" .. kind .. ' expected, got ' ..
    (v == nil and 'no value' or type(v)) .. ')')
end
local function whole(v) return v < 0 and ceil(v) or floor(v) end
-- A whole number between `low` and `high`, else an error with `why`.
local function between(v, low, high, n, name, why)
  if type(v) ~= 'number' then
    v = tonumber(v) or fault("bad argument #" .. n .. " to '" .. name .. "' (number expected, got " ..
      (v == nil and 'no value' or type(v)) .. ')')
  end
  v = whole(v)
  if not (v >= low and v <= high) then fault("bad argument #" .. n .. " to '" .. name .. "' (" .. why .. ')') end
  return v
end
local function flag(v, n, name)
  if type(v) ~= 'boolean' then fault("bad argument #" .. n .. " to '" .. name .. "' (expected boolean value)") end
  return v and '1' or '0'
end

-- An error of the host's own functions is an object; TI's scripts expect a string.
local function fixed(ok, e, ...)
  if ok then return ok, e, ... end
  return false, clean(e)
end
function pcall(...) return fixed(rawpcall(...)) end
function xpcall(f, h) return rawxpcall(f, function(e) return h(clean(e)) end) end

-- string
string.gfind = string.gmatch
function string.split(s, pattern)
  s = want(s, 'string', 1, 'split')
  pattern = pattern == nil and '%s+' or want(pattern, 'string', 2, 'split')
  local list, from = {}, 1
  while true do
    local a, b = find(s, pattern, from)
    if not a or b < a then break end
    list[#list + 1] = sub(s, from, a - 1)
    from = b + 1
  end
  list[#list + 1] = sub(s, from)
  return list
end
string.uchar, string.uChar = uchar, uchar
function string.usub(s, i, j)
  s, i, j = want(s, 'string', 1, 'usub'), want(i, 'number', 2, 'usub'), j or -1
  local c = {}
  for ch in gmatch(s, '[%z\1-\127\194-\244][\128-\191]*') do c[#c + 1] = ch end
  if i < 0 then i = #c + i + 1 end
  if j < 0 then j = #c + j + 1 end
  i, j = i < 1 and 1 or i, j > #c and #c or j
  return i > j and '' or concat(c, '', i, j)
end
string.uSub = string.usub

-- Instances of a class look keys up in it, then in its parent; calling the class makes one and runs its init.
function class(parent)
  local c = {}
  c.__index = function(_, k)
    local v = rawget(c, k)
    if v == nil and parent then v = parent[k] end
    return v
  end
  c.__call = function(proto, ...)
    local o = setmetatable({}, proto)
    if o.init then o:init(...) end
    return o
  end
  return setmetatable(c, c)
end

-- Modules
local modules = {}
function modules.color()
  color = {
    aqua = 0x00FFFF, black = 0x000000, blue = 0x0000FF, brown = 0xA52A2A, darkgray = 0xA9A9A9, dodgerblue = 0x1E90FF,
    fuchsia = 0xFF00FF, gray = 0x808080, green = 0x008000, lightblue = 0xADD8E6, lightgray = 0xD3D3D3,
    lightgrey = 0xD3D3D3, lime = 0x00FF00, magenta = 0xFF00FF, maroon = 0x800000, mediumgray = 0x808080,
    navy = 0x000080, orange = 0xFFA500, red = 0xFF0000, winblue = 0x3399FF, white = 0xFFFFFF, yellow = 0xFFFF00,
  }
  return color
end
-- Bluetooth and serial ports: a script reaches no device here, and hears so as on a computer without them.
local function no_device(more)
  more.UNSUPPORTED, more.ON = 'unsupported', 'on'
  function more.addStateListener(f) want(f, 'function', 1, 'addStateListener')(more.UNSUPPORTED) end
  more.removeStateListener = none
  return more
end
local function no_scan(more)
  more.startScanning, more.stopScanning, more.isScanning = none, none, function() return false end
  return more
end
function modules.ble()
  ble = no_device { OFF = 'off', RESETTING = 'resetting' }
  return ble
end
function modules.bleCentral()
  bleCentral = no_scan {}
  return bleCentral
end
function modules.asi()
  asi = no_scan(no_device {
    STARTING = 'starting', BAUD_RATE_9600 = 9600, BAUD_RATE_115200 = 115200, BAUD_RATE_DEFAULT = 115200,
    READ_TIMEOUT_DEFAULT = 1000,
  })
  return asi
end
-- TI's gives no table, so a script that needs one would fail on a calculator.
function modules.physics()
  physics = new_physics()
  return true
end
-- From here on, a read of a global nobody set is an error.
function modules.strict()
  setmetatable(_G, {
    __index = function(_, k) fault("variable '" .. tostring(k) .. "' is not declared") end,
  })
  return true
end
package = { loaded = { _G = _G, string = string, table = table, math = math, coroutine = coroutine } }
function require(name)
  name = want(name, 'string', 1, 'require')
  local loaded = package.loaded
  if loaded[name] == nil then
    if not modules[name] then fault("module '" .. name .. "' not found:") end
    loaded[name] = modules[name]()
  end
  return loaded[name]
end

-- gc: the methods live in its metatable, so a script can add its own (TI's Stopwatch does, through
-- `platform.withGC(getmetatable)`).
local gc = {}
gc.__index = gc
local families = { sansserif = true, serif = true, uiproportional = true }
local styles = { r = true, b = true, i = true, bi = true, ib = true }
local pens = { thin = 1, small = 1, medium = 3, thick = 5, ['extra-thick'] = 7 }
local lines = { smooth = true, dotted = true, dashed = true }
local aligns = { baseline = true, bottom = true, middle = true, top = true, none = true }
local clips = { set = true, reset = true, intersect = true, null = true }
-- The font of the gc in use, that of the dummy gc of `platform.withGC`, and whether calls are drawn.
local plain = { 'sansserif', 'r', 12 }
local font, dummy, drawing = plain, plain, false
local sizes, known = {}, 0

local function coord(v, n, name)
  v = between(v, -math.huge, math.huge, n, name, '')
  return v > 32000 and 32000 or v < -32000 and -32000 or v
end
local function size(v, n, name)
  if whole(tonumber(v) or 0) < 0 then bad(n, name, 'value must be >= 0') end
  return coord(v, n, name)
end
local function draw(...) if drawing then op(...) end end
local function measured(text)
  -- The app draws 1000 characters at most.
  text = sub(text, 1, 4000)
  local key = concat(font, ' ') .. ' ' .. text
  local s = sizes[key]
  if not s then
    if known >= 2000 then sizes, known = {}, 0 end
    local w, h = ask('measure', font[1], font[2], font[3], text)
    s, known = { floor((tonumber(w) or 0) + 0.5), floor((tonumber(h) or 0) + 0.5) }, known + 1
    sizes[key] = s
  end
  return s
end

function gc:setFont(family, style, points)
  family, style = want(family, 'string', 1, 'setFont'), want(style, 'string', 2, 'setFont')
  if not families[family] then bad(1, 'setFont', "invalid option '" .. family .. "'") end
  if not styles[style] then bad(2, 'setFont', "invalid option '" .. style .. "'") end
  points = between(points, 6, 255, 3, 'setFont', 'value must be 6 to 255')
  local old = font
  font = { family, style, points }
  draw('font', family, style, points)
  return unpack(old)
end
function gc:setPen(thick, style)
  thick = thick == nil and 'thin' or want(thick, 'string', 1, 'setPen')
  style = style == nil and 'smooth' or want(style, 'string', 2, 'setPen')
  if not pens[thick] then bad(1, 'setPen', "invalid option '" .. thick .. "'") end
  if not lines[style] then bad(2, 'setPen', "invalid option '" .. style .. "'") end
  draw('pen', pens[thick], style)
end
function gc:setColorRGB(r, g, b)
  if g == nil and b == nil then
    local v = between(r, 0, 0xFFFFFF, 1, 'setColorRGB', 'value must be a RGB hex integer encoded as 0xRRGGBB')
    r, g, b = floor(v / 65536), floor(v / 256) % 256, v % 256
  else
    -- TI takes any number here.
    local function part(v, n) return max(0, min(255, floor(want(v, 'number', n, 'setColorRGB')))) end
    r, g, b = part(r, 1), part(g, 2), part(b, 3)
  end
  draw('color', r, g, b)
end
function gc:setAlpha(a) draw('alpha', between(a, 0, 255, 1, 'setAlpha', 'value must be 0 to 255')) end
function gc:drawString(text, x, y, align)
  text = want(text, 'string', 1, 'drawString')
  x, y = coord(x, 2, 'drawString'), coord(y, 3, 'drawString')
  align = align == nil and 'none' or want(align, 'string', 4, 'drawString')
  if not aligns[align] then bad(4, 'drawString', "invalid option '" .. align .. "'") end
  if align == 'none' then align = level < 2.3 and 'bottom' or 'top' end
  draw('text', text, x, y, align)
  return x + measured(text)[1]
end
function gc:getStringWidth(text) return measured(want(text, 'string', 1, 'getStringWidth'))[1] end
function gc:getStringHeight(text) return measured(want(text, 'string', 1, 'getStringHeight'))[2] end
for name, kind in pairs { drawRect = 'rect', fillRect = 'fillrect' } do
  gc[name] = function(_, x, y, w, h)
    x, y, w, h = coord(x, 1, name), coord(y, 2, name), size(w, 3, name), size(h, 4, name)
    draw(kind, x, y, w, h)
  end
end
function gc:drawLine(x1, y1, x2, y2)
  draw('line', coord(x1, 1, 'drawLine'), coord(y1, 2, 'drawLine'), coord(x2, 3, 'drawLine'), coord(y2, 4, 'drawLine'))
end
for name, kind in pairs { drawPolyLine = 'poly', fillPolygon = 'fillpoly' } do
  gc[name] = function(_, points)
    want(points, 'table', 1, name)
    local n = #points
    if n % 2 == 1 then bad(1, name, 'point table must have an even number of elements') end
    -- The app draws no more points than this of one shape.
    if n > 8192 then n = 8192 end
    local p = {}
    for i = 1, n do
      p[i] = whole(tonumber(points[i]) or bad(1, name, 'invalid value in list of points'))
    end
    if drawing then op(kind, unpack(p)) end
  end
end
for name, kind in pairs { drawArc = 'arc', fillArc = 'fillarc' } do
  gc[name] = function(_, x, y, w, h, start, turn)
    x, y, w, h = coord(x, 1, name), coord(y, 2, name), size(w, 3, name), size(h, 4, name)
    draw(kind, x, y, w, h, want(start, 'number', 5, name), want(turn, 'number', 6, name))
  end
end
function gc:clipRect(what, x, y, w, h)
  what = want(what, 'string', 1, 'clipRect')
  if not clips[what] then bad(1, 'clipRect', "invalid option '" .. what .. "'") end
  draw('clip', what, coord(x or 0, 2, 'clipRect'), coord(y or 0, 3, 'clipRect'), coord(w or width, 4, 'clipRect'),
    coord(h or height, 5, 'clipRect'))
end
gc.begin, gc.finish = none, none

-- image: a base picture that the app holds, and the matrix that turns and stretches it.
local pictures, picture = setmetatable({}, { __mode = 'k' }), {}
local made = 0
local function image_of(i) return pictures[i] or fault('bad image') end
local function new_picture(p, release)
  local i = newproxy(true)
  local mt = getmetatable(i)
  mt.__index, mt.__gc, mt.__metatable = picture, release, 'cannot access meta-table'
  mt.__tostring = function() return 'TI.Image' end
  pictures[i] = p
  return i
end
image = picture
_R = { IMG = {} }
function picture.new(data)
  if type(data) == 'table' and data.resource then
    return new_picture { base = data.resource, w = data.w, h = data.h, 1, 0, 0, 1 }
  end
  data = want(data, 'string', 1, 'new')
  if #data < 20 then fault('invalid image') end
  local function number(at) return byte(data, at) + byte(data, at + 1) * 256 + byte(data, at + 2) * 65536 end
  local w, h, stride = number(1), number(5), number(13)
  if w < 1 or h < 1 or stride < w * 2 or #data < 20 + stride * h then
    fault('image header mismatches buffer size')
  end
  made = made + 1
  local id = made
  emit('image', id, w, h, stride, data)
  return new_picture({ base = id, w = w, h = h, 1, 0, 0, 1 }, function() emit('drop', id) end)
end
function picture:width() return image_of(self).w end
function picture:height() return image_of(self).h end
function picture:copy(w, h)
  local p = image_of(self)
  w = w == nil and p.w or between(w, 1, 25000, 1, 'copy', 'value must be > 0')
  h = h == nil and p.h or between(h, 1, 25000, 2, 'copy', 'value must be > 0')
  local x, y = w / p.w, h / p.h
  return new_picture { base = p.base, w = w, h = h, p[1] * x, p[2] * x, p[3] * y, p[4] * y, of = p.of or self }
end
function picture:rotate(angle)
  local p = image_of(self)
  local a = rad(want(angle, 'number', 1, 'rotate'))
  local c, s = cos(a), sin(a)
  -- Counterclockwise on a page whose y goes down.
  return new_picture {
    base = p.base,
    w = floor(abs(p.w * c) + abs(p.h * s) + 0.5), h = floor(abs(p.w * s) + abs(p.h * c) + 0.5),
    c * p[1] + s * p[3], c * p[2] + s * p[4], c * p[3] - s * p[1], c * p[4] - s * p[2], of = p.of or self,
  }
end
function gc:drawImage(i, x, y)
  local p = pictures[i] or bad(1, 'drawImage', 'TI.Image expected, got ' .. type(i))
  x, y = coord(x, 2, 'drawImage'), coord(y, 3, 'drawImage')
  draw('image', p.base, x + p.w / 2, y + p.h / 2, p[1], p[2], p[3], p[4])
end

-- platform
platform = { apilevel = '2.7', window = {} }
platform.apiLevel = platform.apilevel
function platform.hw() return 7 end
function platform.isColorDisplay() return true end
function platform.isDeviceModeRendering() return host.handheld or false end
function platform.isTabletModeRendering() return false end
platform.getDeviceID = none
local handler
function platform.registerErrorHandler(f)
  if f ~= nil then want(f, 'function', 1, 'registerErrorHandler') end
  handler = f
end
-- A call that needs a gc of its own: restores what the running on.paint had.
local function with(own, record, f, ...)
  local old, was = font, drawing
  font, drawing = own, record
  local function back(ok, ...)
    dummy = record and dummy or font
    font, drawing = old, was
    if not ok then error((...), 0) end
    return ...
  end
  return back(rawpcall(f, ...))
end
function platform.withGC(f, ...)
  want(f, 'function', 1, 'withGC')
  local args, n = { ... }, select('#', ...) + 1
  args[n] = setmetatable({}, gc)
  return with(dummy, false, f, unpack(args, 1, n))
end
function platform.gc() return setmetatable({}, gc) end
local window = platform.window
function window:width() return width end
function window:height() return height end
function window:invalidate() emit('invalidate') end
function window:setFocus(on) emit('focus', on == false and '0' or '1') end
function window:setBackgroundColor(c)
  emit('background', between(c, 0, 0xFFFFFF, 1, 'setBackgroundColor',
    'value must be a RGB hex integer encoded as 0xRRGGBB'))
end
window.displayInvalidatedRectangles = none
-- The height that a touch keyboard leaves to scroll in: there is no such keyboard.
local scroll_height
function window:getScrollHeight() return scroll_height or height end
function window:setScrollHeight(h)
  scroll_height = between(h, 0, 32767, 1, 'setScrollHeight', 'value must be 0 to 32767')
end

-- timer, cursor, clipboard, document, locale, touch
function timer.start(period)
  period = want(period, 'number', 1, 'start')
  if not (period >= 0.01) then bad(1, 'start', 'expected >= 0.01') end
  emit('timer', floor(period * 1000 + 0.5))
end
function timer.stop() emit('timer', 0) end
local cursors = {}
for name in gmatch('animate,arrow,clear,crosshair,default,diag resize,dilation,dotted arrow,drag grab,excel plus,' ..
  'hand closed,hand open,hand pointer,hide,hollow pointer,interrogation,link select,mod label,pencil,pointer,' ..
  'resize column,resize row,rotation,show,text,translation,unavailable,wait busy,writing,zoom box,zoom in,zoom out',
  '[^,]+') do cursors[name] = true end
cursor = { hide = none, show = none }
function cursor.set(name)
  name = want(name, 'string', 1, 'set')
  if not cursors[name] then bad(1, 'set', "invalid option '" .. name .. "'") end
  emit('cursor', name)
end
clipboard = {}
function clipboard.addText(text) emit('clip', want(text, 'string', 1, 'addText')) end
function clipboard.getText() return (ask('clip')) end
document = { markChanged = function() emit('changed') end }
locale = { name = function() return 'en' end }
local no = function() return false end
local ppi = function() return 96 end
touch = {
  enabled = no, isKeyboardAvailable = no, isKeyboardVisible = no, showKeyboard = none, ppi = ppi, xppi = ppi,
  yppi = ppi,
}

-- toolpalette
local tools, items
toolpalette = {}
function toolpalette.register(menu)
  if menu == nil then
    tools, items = nil, nil
    return emit('menu')
  end
  want(menu, 'table', 1, 'register')
  if #menu > 15 then bad(1, 'register', 'expected no more than 15 tool boxes') end
  local list, flat, index = {}, {}, {}
  for b, box in ipairs(menu) do
    if type(box) ~= 'table' then fault(format('expected tool box %d to be a table', b)) end
    if #box > 31 then fault(format('expected tool box %d to contain 30 or fewer items', b)) end
    if type(box[1]) ~= 'string' then fault(format('expected name of tool box %d to be a string', b)) end
    flat[#flat + 1] = 'b' .. box[1]
    index[box[1]] = index[box[1]] or {}
    for i = 2, #box do
      local item = box[i]
      if item == '-' then
        flat[#flat + 1] = '-'
      else
        if type(item) ~= 'table' then
          fault(format('expected menu item %d of tool box %d to be a table', i - 1, b))
        end
        for at, kind in ipairs { 'string', 'function' } do
          if type(item[at]) ~= kind then fault(format('expected %s in menu item %d of tool box %d', kind, i - 1, b)) end
        end
        list[#list + 1] = { box[1], item[1], item[2] }
        flat[#flat + 1] = 'i' .. item[1]
        index[box[1]][item[1]] = #list
      end
    end
  end
  tools, items = index, list
  emit('menu', unpack(flat))
end
function toolpalette.enable(box, item, on)
  box, item = want(box, 'string', 1, 'enable'), want(item, 'string', 2, 'enable')
  on = flag(on, 3, 'enable')
  if not tools then fault('must register a palette before menu items can be enabled') end
  if not tools[box] then fault('unable to find tool box ' .. box) end
  if not tools[box][item] then fault('unable to find menu item ' .. item .. ' in tool box ' .. box) end
  emit('menuitem', tools[box][item], on)
  return true
end
for _, name in ipairs { 'Cut', 'Copy', 'Paste' } do
  toolpalette['enable' .. name] = function(on)
    if on == nil then bad(1, 'enable' .. name, 'value expected') end
    emit('edit', lower(name), flag(on, 1, 'enable' .. name))
  end
end
function host.menu(n)
  local item = items and items[tonumber(n)]
  if item then item[3](item[1], item[2]) end
end

-- var
var = {}
function var.store(name, ...)
  name = want(name, 'string', 1, 'store')
  if select('#', ...) == 0 then bad(2, 'store', 'value expected') end
  local value = ...
  local kind = type(value)
  if kind ~= 'number' and kind ~= 'string' and kind ~= 'table' and kind ~= 'boolean' then return 'unimplemented type' end
  local text = to_text(value)
  if not text or ask('store', name, text) ~= 'ok' then return 'cannot store' end
end
local function recall(name)
  local text = ask('recall', name)
  if not text then return nil, 'cannot recall variable ' .. name end
  local known, value = from_text(text)
  if not known then return nil, 'incompatible data type' end
  return value
end
function var.recall(name) return recall(want(name, 'string', 1, 'recall')) end
function var.recallStr(name)
  name = want(name, 'string', 1, 'recallStr')
  local text = ask('recallstr', name)
  if not text then return nil, 'cannot recall variable ' .. name end
  return text
end
var.recallstr = var.recallStr
local function cell(col, row, at, name)
  return between(col, 1, 2 ^ 31, at, name, 'expected column number > 0'),
    between(row or 0, 0, 2 ^ 31, at + 1, name, 'expected row number >= 0')
end
function var.recallAt(name, col, row)
  name = want(name, 'string', 1, 'recallAt')
  col, row = cell(col, row, 2, 'recallAt')
  local v = recall(name)
  if type(v) == 'table' and row > 0 then v = v[row] end
  v = type(v) == 'table' and v[col] or nil
  if type(v) ~= 'number' then return nil, 'cannot recall variable ' .. name end
  return v
end
function var.storeAt(name, value, col, row)
  name, value = want(name, 'string', 1, 'storeAt'), want(value, 'number', 2, 'storeAt')
  col, row = cell(col, row, 3, 'storeAt')
  local all, fault = recall(name)
  -- A new name makes a list.
  if all == nil and find(fault, 'cannot recall', 1, true) then all = {} end
  local list = type(all) == 'table' and row > 0 and type(all[row]) == 'table' and all[row] or all
  if type(list) ~= 'table' or type(list[1]) == 'table' or col > #list + (list == all and 1 or 0) then
    return 'cannot store'
  end
  list[col] = value
  return var.store(name, all)
end
function var.makeNumericList(name) return var.store(want(name, 'string', 1, 'makeNumericList'), {}) end
function var.list() return { ask('list') } end
-- 0 for done; TI's numbers for a name that is none (-6) and for one that is not monitored (-5).
local monitored = {}
function var.monitor(name)
  name = want(name, 'string', 1, 'monitor')
  if name == '' or find(name, '^[%d%p%s]') and sub(name, 1, 1) ~= '_' then return -6 end
  monitored[lower(name)] = true
  emit('monitor', name, '1')
  return 0
end
function var.unmonitor(name)
  name = want(name, 'string', 1, 'unmonitor')
  if not monitored[lower(name)] then return -5 end
  monitored[lower(name)] = nil
  emit('monitor', name, '0')
  return 0
end

-- math over the CAS
local digits = { 'Float' }
for i = 1, 12 do digits[i + 1] = 'Float' .. i end
for i = 0, 12 do digits[i + 14] = 'Fix' .. i end
local settings = {
  { 'Display Digits', digits }, { 'Angle Mode', { 'Radian', 'Degree', 'Gradian' } },
  { 'Exponential Format', { 'Normal', 'Scientific', 'Engineering' } },
  { 'Real or Complex Format', { 'Real', 'Rectangular', 'Polar' } },
  { 'Calculation Mode', { 'Auto', 'Approximate', 'Exact' } },
  { 'Vector Format', { 'Rectangular', 'Cylindrical', 'Spherical' } }, { 'Base', { 'Decimal', 'Hex', 'Binary' } },
  { 'Unit System', { 'SI', 'Eng/US' } },
}
local own = {}
local function chosen(what, at, v, list, name)
  if type(v) == 'number' then
    if v < 1 or v > #list then fault(format('%s at index %d must be 1 to %d', what, at, #list)) end
    return whole(v)
  elseif type(v) ~= 'string' then
    fault(format('%s at index %d must be a number or a string', what, at))
  end
  for i, s in ipairs(list) do
    if lower((s:gsub(' ', ''))) == lower((v:gsub(' ', ''))) then return i end
  end
  fault(format("%s '%s' is not valid", what, v))
end
function math.setEvalSettings(changes)
  if changes == nil then own = {} return end
  want(changes, 'table', 1, 'setEvalSettings')
  local names = {}
  for i, s in ipairs(settings) do names[i] = s[1] end
  for i, c in ipairs(changes) do
    if type(c) ~= 'table' then fault(format('expected override %d to be a table', i)) end
    local s = chosen('label', i, c[1], names)
    own[s] = chosen('value', i, c[2], settings[s][2])
  end
end
local function current()
  local doc, out = { ask('settings') }, {}
  for i in ipairs(settings) do out[i] = own[i] or tonumber(doc[i]) or 1 end
  return out
end
function math.getEvalSettings()
  local out = {}
  for i, v in ipairs(current()) do out[i] = { settings[i][1], settings[i][2][v] } end
  return out
end
local function eval(what, text)
  local how, a = ask(what, text, unpack(current()))
  if how == 'value' then return a end
  return nil, tonumber(a) or a or 'cannot evaluate expression'
end
function math.eval(text)
  local v, e = eval('eval', want(text, 'string', 1, 'eval'))
  if not v then return nil, e end
  local known, value = from_text(v)
  if not known then return nil, 'incompatible data type' end
  return value
end
function math.evalStr(text) return eval('evalstr', want(text, 'string', 1, 'evalStr')) end

-- D2Editor: this side holds the text, the cursor and the looks; the app shows them and sends back what the user does.
local editors, numbers = {}, setmetatable({}, { __mode = 'k' })
D2Editor = {}
D2Editor.__index = D2Editor
local function ed(e, name)
  return numbers[e] or fault("bad argument #1 to '" .. name .. "' (TI.D2Editor expected, got " .. type(e) .. ')')
end
function D2Editor.newRichText()
  local e = setmetatable({}, D2Editor)
  local s = { id = #editors + 1, object = e, text = '', cursor = 0, from = 0, turn = 0, visible = true, focus = false }
  editors[s.id], numbers[e] = s, s
  if s.id > 200 then fault('too many text editors') end
  emit('ed', s.id, 'new')
  return e
end
function D2Editor:move(x, y)
  local s, why = ed(self, 'move'), 'value must be -32767 to 32767'
  emit('ed', s.id, 'move', between(x, -32767, 32767, 1, 'move', why), between(y, -32767, 32767, 2, 'move', why))
  return self
end
function D2Editor:resize(w, h)
  local s = ed(self, 'resize')
  if tonumber(w) and w <= 0 or tonumber(h) and h <= 0 then fault('value must be > 0') end
  emit('ed', s.id, 'resize', between(w, 1, 32767, 1, 'resize', 'value must be < 32768'),
    between(h, 1, 32767, 2, 'resize', 'value must be < 32768'))
  return self
end
-- Cursor and selection are borders between characters: 1 is the start of the text, -1 stands for its end, or for no
-- selection.
local function set_text(name)
  return function(self, text, cursor, from)
    local s = ed(self, name)
    text = want(text, 'string', 1, name)
    if #text > 65536 then text = sub(text, 1, 65536) end
    local _, count = gsub(text, '[^\128-\191]', '')
    local function place(v, n)
      v = v == nil and -1 or whole(want(v, 'number', n, name))
      if v < -1 then bad(n, name, 'value must be >= -1') end
      return v ~= -1 and (v < 1 and 1 or v > count + 1 and count + 1 or v) or nil
    end
    local at = place(cursor, 2) or count + 1
    s.cursor, s.from = at, place(from, 3) or at
    s.text, s.turn = text, s.turn + 1
    -- The listener hears of what the user does only, as in TI: it may set the text itself.
    emit('ed', s.id, 'text', s.turn, text, s.cursor, s.from)
    return self
  end
end
D2Editor.setText, D2Editor.setExpression = set_text 'setText', set_text 'setExpression'
-- TI gives nil, not '', for a box without text.
local function held(text) return text ~= '' and text or nil end
function D2Editor:getText() return held(ed(self, 'getText').text) end
function D2Editor:getExpression() return held(ed(self, 'getExpression').text) end
function D2Editor:getExpressionSelection()
  local s = ed(self, 'getExpressionSelection')
  if not held(s.text) then return nil end
  return s.text, s.cursor, s.from
end
function D2Editor:hasFocus() return ed(self, 'hasFocus').focus end
function D2Editor:isVisible() return ed(self, 'isVisible').visible end
function D2Editor:setFocus(on)
  local s = ed(self, 'setFocus')
  if on ~= false then
    for _, other in ipairs(editors) do other.focus = false end
  end
  s.focus = on ~= false
  emit('ed', s.id, 'focus', s.focus and '1' or '0')
  return self
end
function D2Editor:setVisible(on)
  local s = ed(self, 'setVisible')
  local f = flag(on, 1, 'setVisible')
  s.visible = on
  emit('ed', s.id, 'visible', f)
  return self
end
for name, key in pairs { setReadOnly = 'readonly', setSelectable = 'selectable', setDisable2DinRT = 'flat' } do
  D2Editor[name] = function(self, on)
    emit('ed', ed(self, name).id, key, on == false and '0' or '1')
    return self
  end
end
function D2Editor:setColorable()
  ed(self, 'setColorable')
  return self
end
function D2Editor:setWordWrapWidth(width)
  emit('ed', ed(self, 'setWordWrapWidth').id, 'wrap', between(width, -32767, 32767, 1, 'setWordWrapWidth',
    'value must be -32767 to 32767'))
  return self
end
for name, key in pairs { setBorderColor = 'bordercolor', setTextColor = 'color', setBackgroundColor = 'background' } do
  D2Editor[name] = function(self, c)
    emit('ed', ed(self, name).id, key, between(c, 0, 0xFFFFFF, 1, name,
      'value must be a RGB hex integer encoded as 0xRRGGBB'))
    return self
  end
end
function D2Editor:setBorder(width)
  emit('ed', ed(self, 'setBorder').id, 'border', between(width, 0, 10, 1, 'setBorder', 'value must be 0 to 10'))
  return self
end
function D2Editor:setFontSize(points)
  emit('ed', ed(self, 'setFontSize').id, 'size', between(points, 6, 255, 1, 'setFontSize', 'value must be 6 to 255'))
  return self
end
function D2Editor:setMainFont(family, style, points)
  family, style = want(family, 'string', 1, 'setMainFont'), style == nil and 'r' or want(style, 'string', 2, 'setMainFont')
  if not families[family] then bad(1, 'setMainFont', "invalid option '" .. family .. "'") end
  if not styles[style] then bad(2, 'setMainFont', "invalid option '" .. style .. "'") end
  emit('ed', ed(self, 'setMainFont').id, 'font', family, style)
  return points == nil and self or self:setFontSize(points)
end
for name, box in pairs { createMathBox = '\\0el {}', createChemBox = '\\0chem {}' } do
  D2Editor[name] = function(self)
    local s = ed(self, name)
    local at = s.cursor
    return self:setExpression(string.usub(s.text, 1, at - 1) .. box .. string.usub(s.text, at), at + #box - 1)
  end
end
function D2Editor:setTextChangeListener(f)
  ed(self, 'setTextChangeListener').changed = f ~= nil and want(f, 'function', 1, 'setTextChangeListener') or nil
  return self
end
function D2Editor:setSizeChangeListener(f)
  local s = ed(self, 'setSizeChangeListener')
  s.resized = f ~= nil and want(f, 'function', 1, 'setSizeChangeListener') or nil
  emit('ed', s.id, 'watch', f and '1' or '0')
  return self
end
function D2Editor:registerFilter(filter)
  local s, names = ed(self, 'registerFilter'), {}
  s.filter = filter ~= nil and want(filter, 'table', 1, 'registerFilter') or {}
  for name, f in pairs(s.filter) do
    if type(name) == 'string' and type(f) == 'function' then names[#names + 1] = name end
  end
  emit('ed', s.id, 'filter', unpack(names))
  return self
end
-- What the user did in an editor. `turn` says which of the script's own texts it was typed on.
function host.edtext(id, turn, text, cursor, from)
  local s = editors[tonumber(id)]
  if not s or tonumber(turn) ~= s.turn then return end
  local new = text ~= s.text
  s.text, s.cursor, s.from = text, tonumber(cursor), tonumber(from)
  if new and s.changed then s.changed(s.object) end
end
function host.edfocus(id, on)
  local s = editors[tonumber(id)]
  if s then s.focus = on == '1' end
end
function host.edsize(id, w, h)
  local s = editors[tonumber(id)]
  if s and s.resized then s.resized(s.object, tonumber(w), tonumber(h)) end
end
-- An event that the script filters: the app acts on it only when the filter lets it pass, which is `false` and not
-- nothing.
function host.edkey(id, name, ...)
  local s = editors[tonumber(id)]
  local f = s and s.filter and s.filter[name]
  if not f or f(...) == false then emit('ed', id, 'pass', name, ...) end
end

-- Events
on = {}
local function call(name, ...)
  local f = on[name]
  if type(f) == 'function' then return f(...) end
end
host.call = call
local arrows = { up = 'arrowUp', down = 'arrowDown', left = 'arrowLeft', right = 'arrowRight' }
function host.arrowKey(key)
  if type(on[arrows[key]]) == 'function' then return on[arrows[key]]() end
  call('arrowKey', key)
end
-- A script that knows one of the two Enter keys gets it from both.
function host.returnKey() return call(on.returnKey and 'returnKey' or 'enterKey') end
function host.enterKey() return call(on.enterKey and 'enterKey' or 'returnKey') end
for _, name in ipairs { 'mouseDown', 'mouseUp', 'mouseMove', 'rightMouseDown', 'rightMouseUp', 'grabDown', 'grabUp' } do
  host[name] = function(x, y) call(name, tonumber(x), tonumber(y)) end
end
function host.varChange(...)
  local answer = call('varChange', { ... })
  if type(answer) == 'number' and answer ~= 0 then emit('veto', answer, ...) end
end
function host.size(w, h) width, height = tonumber(w), tonumber(h) end
function host.resize(w, h)
  host.size(w, h)
  call('resize', width, height)
end
function host.paint()
  local f = on.paint
  if type(f) ~= 'function' then return end
  if level < 2.4 then return with(plain, true, f, setmetatable({}, gc)) end
  with(plain, true, f, setmetatable({}, gc), 0, 0, width, height)
end
-- Whether the script's own handler took the error.
function host.error(line, message, stack)
  local f = handler
  return f and f(tonumber(line), message, stack, {}) and true or false
end

-- on.save's table as TI writes it into the document: Lua text that builds the table.
local function value_text(v) return type(v) == 'string' and format('%q', v) or tostring(v) end
local function write(out, name, seen, v)
  if type(v) ~= 'table' then
    out[#out + 1] = name .. '=' .. value_text(v)
  elseif seen[v] then
    out[#out + 1] = name .. '=' .. seen[v]
  else
    seen[v] = name
    out[#out + 1] = name .. '={}'
    for k, x in pairs(v) do write(out, name .. '[' .. value_text(k) .. ']', seen, x) end
  end
end
function host.save()
  local state = call('save')
  if state == nil then return emit('state', '') end
  local out = { 'local s' }
  write(out, 's', {}, state)
  out[#out + 1] = 'return s'
  emit('state', concat(out, '\n'))
end

function host.start(api, w, h, handheld, state, source, ...)
  level = tonumber(api) or 2.7
  platform.apilevel, platform.apiLevel = api, api
  host.handheld = handheld == '1'
  host.size(w, h)
  local images = { ... }
  for i = 1, #images, 3 do
    _R.IMG[images[i]] = { resource = -(i + 2) / 3, w = tonumber(images[i + 1]), h = tonumber(images[i + 2]) }
  end
  source()
  call(level < 2 and 'create' or 'construction')
  if state ~= '' then
    local f = load_text(state, 'state')
    if f then
      local ok, saved = rawpcall(setfenv(f, {}))
      if ok then call('restore', saved) end
    end
  end
  host.resize(w, h)
  call('activate')
end
return host
