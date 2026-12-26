//! TI's `physics` library in the real `nspire-lua-host`.

use std::path::Path;
use std::time::Duration;

use nspire_lua::{Event, Request, Session, Start};

/// What a script prints, a line each, and its errors as `error: …`. `p` is the library.
fn run(source: &str) -> String {
	let host = Path::new(env!("CARGO_BIN_EXE_nspire-lua-host"));
	let source = format!("require 'physics' local p = physics local V = p.Vect {source}");
	let reply = Session::start(host)
		.expect("host starts")
		.request(
			Request::Start(Start {
				source: &source,
				width: 318,
				height: 212,
				..Start::default()
			}),
			Duration::from_secs(8),
		)
		.expect("the host answers");
	let lines = reply.events.iter().filter_map(|e| match e {
		Event::Print(m) => Some(m.replace('\t', " ")),
		Event::Error(m) => Some(format!("error: {m}")),
		_ => None,
	});
	lines.collect::<Vec<_>>().join("\n")
}

#[test]
fn every_call_of_the_guide_is_there() {
	let shape = "BB body collisionType data friction group layers pointQuery rawBB restitution segmentQuery sensor \
	             setCollisionType setData setFriction setGroup setLayers setRestitution setSensor setSurfaceV surfaceV";
	let joint = "bodyA bodyB maxForce setMaxForce biasCoef setBiasCoef maxBias setMaxBias impulse data setData";
	let mut script = String::from(
		"local function has(name, list) for m in list:gmatch('%S+') do\n\
		 if type(p[name][m]) ~= 'function' then print(name, m) end end end\n",
	);
	for (class, own, common) in [
		(
			"misc",
			"INFINITY momentForBox momentForCircle momentForPoly momentForSegment",
			"",
		),
		(
			"Vect",
			"add clamp cross dist distsq dot eql length lengthsq lerp lerpconst mult near neg normalize normalizeSafe \
			 perp project rotate rperp setx sety slerp slerpconst sub toangle unrotate x y",
			"",
		),
		(
			"BB",
			"b clampVect containsBB containsVect expand intersects l merge r setb setl setr sett t wrapVect",
			"",
		),
		(
			"Body",
			"activate angle angVel applyForce applyImpulse data force isRogue isSleeping kineticEnergy local2World mass \
			 moment pos resetForces rot setAngle setAngVel setData setForce setMass setMoment setPos setPositionFunc \
			 setTorque setVel setVelocityFunc setVLimit setWLimit sleep sleepWithGroup torque updatePosition \
			 updateVelocity vel vLimit wLimit world2Local",
			"",
		),
		("CircleShape", "offset radius", shape),
		("PolyShape", "numVerts points vert", shape),
		("SegmentShape", "a b normal radius", shape),
		(
			"Space",
			"addBody addCollisionHandler addConstraint addPostStepCallback addShape addStaticShape damping data \
			 elasticIterations gravity idleSpeedThreshold iterations pointQuery pointQueryFirst rehashShape \
			 rehashStatic removeBody removeCollisionHandler removeConstraint removeShape removeStaticShape \
			 resizeActiveHash resizeStaticHash segmentQuery segmentQueryFirst setDamping setData setElasticIterations \
			 setGravity setIdleSpeedThreshold setIterations setSleepTimeThreshold sleepTimeThreshold step",
			"",
		),
		(
			"DampedRotarySpring",
			"restAngle setRestAngle stiffness setStiffness damping setDamping",
			joint,
		),
		(
			"DampedSpring",
			"anchr1 setAnchr1 anchr2 setAnchr2 restLength setRestLength stiffness setStiffness damping setDamping",
			joint,
		),
		("GearJoint", "phase setPhase ratio setRatio", joint),
		(
			"GrooveJoint",
			"anchr2 setAnchr2 grooveA setGrooveA grooveB setGrooveB grooveN",
			joint,
		),
		("PinJoint", "anchr1 setAnchr1 anchr2 setAnchr2 dist setDist", joint),
		("PivotJoint", "anchr1 setAnchr1 anchr2 setAnchr2", joint),
		(
			"RatchetJoint",
			"angle setAngle phase setPhase ratchet setRatchet",
			joint,
		),
		("RotaryLimitJoint", "min setMin max setMax", joint),
		("SimpleMotor", "rate setRate", joint),
		(
			"SlideJoint",
			"anchr1 setAnchr1 anchr2 setAnchr2 min setMin max setMax",
			joint,
		),
	] {
		script += &format!("has('{class}', '{own} {common}')\n");
	}
	assert_eq!(run(&script), "");
}

#[test]
fn vectors_and_boxes() {
	let out = run(
		"local v = V(3, 4) local function s(v) return string.format('%.3f,%.3f', v:x(), v:y()) end\n\
		 print(v:length(), v:lengthsq(), v:dot(V(1, 2)), v:cross(V(1, 2)), v:dist(V(0, 0)), v:near(V(3, 5), 2))\n\
		 print(s(v + V(1, 1)), s(v - V(1, 1)), s(-v), v == V(3, 4), v ~= V(3, 4), v:eql(V('3', 4)))\n\
		 print(s(V(math.pi / 2)), s(V(v)), s(V()), s(V(1, 2, 3)), s(v:perp()), s(v:rperp()), s(v:clamp(1)))\n\
		 print(s(v:lerp(V(5, 6), 0.5)), s(v:normalize()), s(V(0, 0):normalizeSafe()), s(v:rotate(V(0, 1))))\n\
		 print(v:setx(9):x(), v:sety(8) == v, s(v), v:mult(2):y())\n\
		 local b = p.BB(0, 0, 10, 5)\n\
		 print(b:l(), b:b(), b:r(), b:t(), b:sett(6):t(), b:containsVect(V(1, 1)), b:intersects(p.BB(10, 6, 11, 7)))\n\
		 print(s(b:clampVect(V(20, -3))), s(b:wrapVect(V(-3, 13))), b:expand(V(-1, 0)):l(), b:merge(p.BB(1, 1, 30, 2)):r())\n\
		 function p.Vect:half() return self:mult(0.5) end print(v:half():x())",
	);
	assert_eq!(
		out,
		"5 25 11 2 5 true\n4.000,5.000 2.000,3.000 -3.000,-4.000 true false true\n\
		 0.000,1.000 3.000,4.000 0.000,0.000 0.000,0.000 -4.000,3.000 4.000,-3.000 0.600,0.800\n\
		 4.000,5.000 0.600,0.800 0.000,0.000 -4.000,3.000\n9 true 9.000,8.000 16\n0 0 10 5 6 true true\n\
		 10.000,0.000 7.000,1.000 -1 30\n4.5"
	);
}

#[test]
fn a_ball_falls_as_far_as_in_the_original() {
	let out = run("local s = p.Space():setGravity(V(0, -100)):setDamping(0.9)\n\
		 local b = p.Body(2, p.misc.momentForCircle(2, 0, 10, V(0, 0))):setPos(V(3, 500)):setAngVel(1)\n\
		 s:addBody(b):addShape(p.CircleShape(b, 10, V(0, 0)))\n\
		 for i = 1, 50 do s:step(1 / 50) end print(string.format('%.9f %.9f', b:pos():y(), b:angle()))");
	// The line of the 50th step in the original's numbers.
	let original = include_str!("../../nspire-physics/tests/original.txt");
	let line = original
		.lines()
		.find(|l| l.starts_with("fall 50 0 "))
		.expect("the scene");
	let n: Vec<f64> = line.split(' ').skip(3).filter_map(|n| n.parse().ok()).collect();
	assert_eq!(out, format!("{:.9} {:.9}", n[1], n[2]));
}

#[test]
fn objects_keep_what_the_script_gave_them() {
	let out = run("local s, b = p.Space(), p.Body(1, 2)\n\
		 local c = p.CircleShape(b, 5, V(1, 2)):setData({ name = 'ball' }):setFriction(0.5):setLayers(-1):setGroup(3)\n\
		 local f = p.SegmentShape(nil, V(-50, 0), V(50, 0), 1)\n\
		 local q = p.PolyShape(b, { V(0, 0), V(0, 9), V(9, 0) }, V(1, 1))\n\
		 print(c:body() == b, c:data().name, c:friction(), c:layers(), c:group(), c:radius(), c:offset():y(), f:body())\n\
		 print(q:numVerts(), q:vert(2):y(), q:vert(4), #q:points(), f:normal():y(), f:a():x(), f:radius())\n\
		 print(b:data(), b:setData(b):data() == b, data, s:setData(7):data(), c:setSensor(0):sensor(), c:setSensor(nil):sensor())\n\
		 print(b:isRogue(), s:addBody(b) == s, b:isRogue(), b:isSleeping(), b:mass(), b:moment(), b:kineticEnergy())\n\
		 s:addShape(c):addShape(f):addShape(q) b:setPos(V(0, 20)) print(c:rawBB():t(), c:BB():t(), f:BB():l())\n\
		 s:rehashShape(c)\n\
		 print(s:pointQueryFirst(V(1, 22), -1, 0) == c, s:pointQueryFirst(V(1, 22), -1, 3), s:pointQueryFirst(V(0, 0), 1, 0) == f)\n\
		 local hit = s:segmentQueryFirst(V(1, 100), V(1, 0), -1, 0)\n\
		 print(hit.shape == c, hit.t, hit.n:near(V(0, 1), 1e-9), hit:hitPoint(V(1, 100), V(1, 0)):y(), hit:hitDist(V(1, 100), V(1, 0)))\n\
		 s:segmentQuery(V(1, 100), V(1, -50), -1, 0, function(shape, t, n) print(shape == c, shape == f, t * 150, n:y() > 0.7) end)\n\
		 s:pointQuery(V(1, 22), -1, 0, function(shape) print(shape:data().name) end)\n\
		 print(c:pointQuery(V(1, 22)), c:segmentQuery(V(90, 90), V(91, 91)), s:removeShape(c):pointQueryFirst(V(1, 22), -1, 0))\n\
		 print(s:removeBody(b) == s, b:isRogue(), s:removeStaticShape(f):pointQueryFirst(V(0, 0), 1, 0))");
	assert_eq!(
		out,
		"true ball 0.5 4294967295 3 5 2 nil\n3 10 nil 3 1 -50 1\nnil true nil 7 true false\n\
		 true true false false 1 2 0\n7 27 -51\ntrue nil true\ntrue 0.73 true 27 73\nfalse true 99 true\n\
		 true false 73 true\nfalse false 90 true\nball\ntrue nil nil\ntrue true nil"
	);
}

#[test]
fn joints_have_their_values() {
	let out = run(
		"local a, b = p.Body(1, 1), p.Body(1, 1):setPos(V(10, 0)) local o = V(0, 0)\n\
		 local pin = p.PinJoint(a, b, V(1, 0), V(-1, 0)) print(pin:dist(), pin:setDist(3):dist(), pin:bodyA() == a, pin:bodyB() == b)\n\
		 print(p.PivotJoint(a, b, V(4, 0)):anchr2():x(), p.PivotJoint(nil, b, V(4, 0), V(1, 2)):anchr2():y(), p.PivotJoint(nil, b, o):bodyA())\n\
		 local g = p.GrooveJoint(a, b, o, V(10, 0), V(1, 1)) print(g:grooveN():y(), g:setGrooveB(V(0, 5)):grooveN():x(), g:setAnchr2(V(6, 7)):anchr2():y())\n\
		 local m = p.SimpleMotor(a, b, 3) print(m:rate(), m:maxForce() == p.misc.INFINITY(), m:setMaxForce(5):maxForce(), m:biasCoef() - 0.1 < 1e-6, m:impulse())\n\
		 local r = p.DampedRotarySpring(a, b, 1, 2, 3) print(r:restAngle(), r:stiffness(), r:setDamping(9):damping(), r:setData('x'):data())\n\
		 local d = p.DampedSpring(a, b, o, o, 4, 5, 6) print(d:restLength(), d:setStiffness(1):stiffness(), d:damping())\n\
		 print(p.GearJoint(a, b, 1, 2):ratio(), p.RatchetJoint(a, b, 1, 2):ratchet(), p.RotaryLimitJoint(a, b, 1, 2):max(), p.SlideJoint(a, b, o, o, 1, 2):min())\n\
		 local s = p.Space():addBody(a):addBody(b):addConstraint(m):addConstraint(m) s:step(0.1) print(b:angVel() < 0, m:impulse() > 0)\n\
		 s:removeConstraint(m):removeConstraint(m)",
	);
	assert_eq!(
		out,
		"8 3 true true\n-6 2 nil\n1 -1 7\n3 true 5 true 0\n1 2 9 x\n4 1 6\n2 2 2 1\ntrue true"
	);
}

#[test]
fn a_wrong_argument_is_named() {
	for (call, why) in [
		("p.Body(1)", "bad argument #3 to 'Body' (number expected, got no value)"),
		(
			"p.Body({}, 1)",
			"bad argument #2 to 'Body' (number expected, got table)",
		),
		(
			"V(1, 2):add(3)",
			"bad argument #1 to 'add' (TI.cpVect expected, got number)",
		),
		("V.x(3)", "bad argument #1 to 'x' (TI.cpVect expected, got number)"),
		(
			"p.Body(1, 1).pos()",
			"bad argument #1 to 'pos' (TI.cpBody expected, got no value)",
		),
		(
			"p.Space():addShape(p.Body(1, 1))",
			"bad argument #1 to 'addShape' (shape expected, got userdata)",
		),
		(
			"p.Space():addConstraint()",
			"bad argument #1 to 'addConstraint' (constraint expected, got no value)",
		),
		(
			"p.PolyShape(nil, { V(0, 0), V(1, 1) }, V(0, 0))",
			"number of vertices must be >= 3",
		),
		(
			"p.misc.momentForPoly(1, 5, V(0, 0))",
			"bad argument #2 to 'momentForPoly' (table expected, got number)",
		),
		(
			"p.CircleShape(nil, 1, V(0, 0)):BB()",
			"calling 'BB' on bad self (must add static shape to the space first)",
		),
		(
			"p.Body(1, 1):sleep()",
			"calling 'sleep' on bad self (expected body to be in a space)",
		),
		(
			"p.Body(1, 1):setVelocityFunc()",
			"bad argument #1 to 'setVelocityFunc' (expected function or nil)",
		),
		(
			"p.Space():addCollisionHandler(1, 2)",
			"bad argument #3 to 'addCollisionHandler' (table expected, got no value)",
		),
		(
			"p.Space():addPostStepCallback(V(0, 0), print)",
			"(expected a body, shape, or constraint)",
		),
	] {
		let out = run(&format!("\nlocal r = {call}"));
		assert!(
			out.starts_with("error: script:2: ") && out.contains(why),
			"{call}: {out}"
		);
	}
}

#[test]
fn handlers_hear_of_a_bounce_and_remove_after_the_step() {
	let out = run("local s = p.Space():setGravity(V(0, -100))\n\
		 local floor = p.SegmentShape(nil, V(-50, 0), V(50, 0), 1):setCollisionType(1):setRestitution(1)\n\
		 local b = p.Body(1, 1):setPos(V(0, 20)) local c = p.CircleShape(b, 5, V(0, 0)):setCollisionType(2):setRestitution(1)\n\
		 s:addBody(b):addShape(c):addStaticShape(floor)\n\
		 local seen = {} local h\n\
		 h = { begin = function(a, space, t)\n\
		     local one, two = a:shapes() local x, y = a:bodies()\n\
		     print('begin', space == s, t == h, t.space == s, a:a() == c, two == floor, x == b, y, #a, a:isFirstContact())\n\
		     print(a:normal(1):y(), a:depth(1) < 0, a:point(2), a:elasticity(), pcall(s.removeShape, s, c))\n\
		     print(pcall(s.step, s, 1)) print(s:pointQueryFirst(b:pos(), -1, 0) == c)\n\
		     s:addPostStepCallback(b, function(space, o) print('after', space == s, o == b) o:setData('hit') end)\n\
		     s:addPostStepCallback(b, function() print 'never' end)\n\
		     return true end,\n\
		   postSolve = function(a) seen.impulse = a:totalImpulse():y() == a:impulse(true):y() and a:totalImpulse():y() end,\n\
		   separate = function(a) print('separate', b:vel():y() > 0, b:data())\n\
		     a:a():body():setVel(V(0, 0)) s:removeShape(c):removeBody(b) end }\n\
		 s:addCollisionHandler(2, 1, h)\n\
		 for i = 1, 40 do s:step(0.02) end print(seen.impulse < 0, s:pointQueryFirst(b:pos(), -1, 0), b:isRogue())");
	let locked = "cannot add or remove a shape, body, or constaint from this callback";
	assert_eq!(
		out,
		format!(
			"begin true true true true true true nil 1 true\n-1 true nil 1 false script:9: {locked}\n\
			 false script:10: cannot step a space from this callback\ntrue\nafter true true\nseparate true hit\ntrue nil true"
		)
	);
}

#[test]
fn a_handler_without_an_answer_lets_shapes_pass() {
	let falls = |handler: &str| {
		run(&format!(
			"local s = p.Space():setGravity(V(0, -100)):addCollisionHandler(0, 0, {{ {handler} }})\n\
			 local b = p.Body(1, 1):setPos(V(0, 10)) s:addBody(b):addShape(p.CircleShape(b, 5, V(0, 0)))\n\
			 s:addShape(p.SegmentShape(nil, V(-50, 0), V(50, 0), 1))\n\
			 for i = 1, 100 do s:step(0.02) end print(b:pos():y() < 0)"
		))
	};
	assert_eq!(falls(""), "false");
	assert_eq!(falls("begin = function() return 0 end"), "false");
	assert_eq!(falls("begin = function() end"), "true");
	assert_eq!(falls("preSolve = function() return false end"), "true");
}

#[test]
fn a_body_moves_by_the_functions_of_the_script() {
	let out = run(
		"local s = p.Space():setGravity(V(0, -10)) local b = p.Body(1, 1) s:addBody(b)\n\
		 b:setVelocityFunc(function(body, g, damping, dt) print(body == b, g:y(), damping, dt) body:updateVelocity(V(5, 0), damping, dt) end)\n\
		 b:setPositionFunc(function(body, dt) body:updatePosition(dt) body:setPos(body:pos() + V(0, 1)) end)\n\
		 s:step(1):step(1) print(b:pos():x(), b:pos():y(), b:vel():x())\n\
		 b:setVelocityFunc(nil):setPositionFunc(nil) s:step(1) print(b:pos():x(), b:pos():y(), b:vel():y())\n\
		 s:setSleepTimeThreshold(5) b:sleep() s:step(1) print(b:isSleeping(), b:pos():x(), b:setVel(V(0, 0)):isSleeping())",
	);
	assert_eq!(out, "true -10 1 1\ntrue -10 1 1\n5 2 10\n15 2 -10\ntrue 15 false");
}

#[test]
fn an_error_in_a_callback_names_its_line_and_the_scene_goes_on() {
	let out = run("local s = p.Space() local one, two = p.Body(1, 1), p.Body(1, 1)\n\
		 s:addBody(one):addBody(two):addShape(p.CircleShape(one, 5, V(0, 0))):addShape(p.CircleShape(two, 5, V(1, 0)))\n\
		 s:addCollisionHandler(0, 0, { begin = function()\nerror('no') end })\n\
		 print(pcall(s.step, s, 0.1)) s:removeCollisionHandler(0, 0)\n\
		 print(pcall(s.pointQuery, s, V(0, 0), -1, 0, function() error('stop', 0) end))\n\
		 s:addPostStepCallback(one, function() error('late', 0) end) print(pcall(s.step, s, 0.1))\n\
		 for i = 1, 50 do s:step(0.1) end print(one:pos():dist(two:pos()) > 5) s:removeBody(one)");
	assert_eq!(out, "false script:4: no\nfalse stop\nfalse late\ntrue");
}

#[test]
fn a_scene_cannot_run_or_grow_for_ever() {
	for work in [
		// Too many turns of the solver, and a way through too many cells.
		"local b = p.Body(1, 1) s:addBody(b):setIterations(2e9):step(1)",
		"s:segmentQueryFirst(V(0, 0), V(1e300, 1e299), -1, 0)",
		"local b = p.Body(1, 1) local function again() s:addPostStepCallback(b, again) end again() s:step(1)",
	] {
		let out = run(&format!("local s = p.Space() {work}"));
		assert_eq!(out, "error: script:1: the script ran too long", "{work}");
	}

	let full = "error: script:1: memory exhausted, script stopped";
	// So many small bodies reach one limit or the other.
	let out = run("local list = {} for i = 1, 1e6 do list[i] = p.Body(1, 1) end");
	assert!(
		out == full || out == "error: script:1: the script ran too long",
		"{out}"
	);
	for work in [
		"for i = 1, 1e6 do list[i] = p.Space() end",
		"list[1] = p.Space():resizeActiveHash(1, 1e9)",
		"local s = p.Space() for i = 1, 3000 do local b = p.Body(1, 1) s:addBody(b):addShape(p.CircleShape(b, 9, V(0, 0))) end s:step(1)",
	] {
		assert_eq!(run(&format!("local list = {{}} {work}")), full, "{work}");
	}
}

#[test]
fn scenes_that_nobody_uses_make_room_for_new_ones() {
	let out = run("for i = 1, 2000 do\n\
		 local s, b = p.Space(), p.Body(1, 1) b:setData({ s, b }) s:setData(b) s:addBody(b)\n\
		 s:addCollisionHandler(0, 0, { begin = function() return s end }) s:addShape(p.CircleShape(b, 5, V(0, 0))) s:step(0.1)\n\
		 end print 'done'");
	assert_eq!(out, "done");
}

#[test]
fn deep_and_long_scenes_do_not_break_the_stack() {
	let out = run("local list = {} for i = 1, 400 do\n\
		 local s = p.Space():resizeActiveHash(50, 1):resizeStaticHash(50, 1) list[i] = s\n\
		 local a, b = p.Body(1, 1), p.Body(1, 1) s:addBody(a):addBody(b)\n\
		 s:addShape(p.CircleShape(a, 5, V(0, 0))):addShape(p.CircleShape(b, 5, V(1, 0)))\n\
		 s:addCollisionHandler(0, 0, { begin = function() if list[i + 1] then list[i + 1]:step(0.1) end end }) end\n\
		 print(pcall(list[1].step, list[1], 0.1))");
	assert_eq!(out, "false C stack overflow");
	let out = run("local s, first, last = p.Space():setSleepTimeThreshold(1)\n\
		 for i = 1, 9000 do local b = p.Body(1, 1) s:addBody(b) b:sleepWithGroup(last) last = b first = first or b end\n\
		 print(first:isSleeping(), first:activate():isSleeping(), last:isSleeping())");
	assert_eq!(out, "true false false");
}
