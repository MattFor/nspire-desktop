//! A GUI case for the scripts' `physics` library: a scene that a page draws while it moves.

use super::lua::{count, discard, open, wait_value};
use super::{Ctx, check, tab};

/// A slope with a ball, three boxes on each other, a pendulum and a weight on a spring, seen from the side.
const SCENE: &str = "platform.apilevel = '2.4'
require 'physics'
local V, INF = physics.Vect, physics.misc.INFINITY()
local space = physics.Space():setGravity(V(0, 300)):setIterations(20)
local balls, boxes, lines, rods = {}, {}, {}, {}
local function line(x1, y1, x2, y2)
  space:addStaticShape(physics.SegmentShape(nil, V(x1, y1), V(x2, y2), 2):setFriction(0.8))
  lines[#lines + 1] = { x1, y1, x2, y2 }
end
local function ball(x, y, r)
  local body = physics.Body(1, physics.misc.momentForCircle(1, 0, r, V(0, 0))):setPos(V(x, y))
  space:addBody(body):addShape(physics.CircleShape(body, r, V(0, 0)):setFriction(0.8))
  balls[#balls + 1] = { body = body, r = r }
  return body
end
local function box(x, y, a)
  local corners = { V(-a, -a), V(-a, a), V(a, a), V(a, -a) }
  local body = physics.Body(1, physics.misc.momentForBox(1, 2 * a, 2 * a)):setPos(V(x, y))
  local shape = physics.PolyShape(body, corners, V(0, 0)):setFriction(0.8)
  space:addBody(body):addShape(shape)
  boxes[#boxes + 1] = shape
end
line(10, 190, 300, 190) line(10, 60, 110, 110) line(300, 190, 300, 150)
ball(25, 45, 9)
for i = 0, 2 do box(240, 175 - 25 * i, 12) end
local weight = ball(200, 30, 8)
space:addConstraint(physics.PinJoint(nil, weight, V(150, 20), V(0, 0)))
rods[1] = { V(150, 20), weight }
local hung = ball(280, 60, 8)
space:addConstraint(physics.DampedSpring(nil, hung, V(280, 10), V(0, 0), 30, 40, 1))
rods[2] = { V(280, 10), hung }
local steps = 0
function on.timer()
  steps = steps + 1
  space:step(0.02)
  platform.window:invalidate()
  if steps == 15 or steps == 400 then
    timer.stop()
    var.store('ball', math.floor(balls[1].body:pos():y() + 0.5))
    var.store('top', math.floor(boxes[3]:body():pos():y() + 0.5))
    var.store('steps', steps)
  end
end
function on.arrowKey() timer.start(0.01) end
function on.paint(gc)
  gc:setPen('medium')
  for _, l in ipairs(lines) do gc:drawLine(unpack(l)) end
  gc:setColorRGB(120, 120, 120)
  for _, r in ipairs(rods) do gc:drawLine(r[1]:x(), r[1]:y(), r[2]:pos():x(), r[2]:pos():y()) end
  gc:setColorRGB(0, 90, 160)
  for _, b in ipairs(balls) do
    local p = b.body:pos()
    gc:fillArc(p:x() - b.r, p:y() - b.r, 2 * b.r, 2 * b.r, 0, 360)
  end
  gc:setColorRGB(200, 60, 40)
  for _, shape in ipairs(boxes) do
    local at = {}
    for _, p in ipairs(shape:points()) do at[#at + 1] = p:x() at[#at + 1] = p:y() end
    gc:fillPolygon(at)
  end
end
timer.start(0.01)
";

/// The scene moves, and comes to rest where it must: the ball on the floor, the boxes on each other.
fn physics_scene(c: &Ctx) -> Result<(), String> {
	open(c, "zzphysics.tns", &[SCENE])?;
	let (ball, boxes) = ([0, 90, 160], [200, 60, 40]);
	wait_value(c, "steps", "15")?;
	c.h.pump(200);
	let seen = (
		count(c, "physics-start.png", ball)?,
		count(c, "physics-start.png", boxes)?,
	);
	c.h.focus(&c.w.win)?;
	tab(c)?.focus_page();
	c.h.xdotool(&["key", "Right"])?;
	wait_value(c, "steps", "400")?;
	wait_value(c, "ball", "179")?;
	wait_value(c, "top", "128")?;
	c.h.pump(200);
	let rest = (
		count(c, "physics-rest.png", ball)?,
		count(c, "physics-rest.png", boxes)?,
	);
	// Three circles of radius 8 and 9 and three squares of 24.
	for n in [seen, rest] {
		check(n.0 > 1400 && n.1 > 3300, || format!("{seen:?} {rest:?}"))?;
	}
	discard(c)
}

pub const TESTS: &[(&str, super::Test)] = &[("physics_scene", physics_scene)];
