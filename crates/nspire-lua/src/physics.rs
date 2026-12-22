//! TI's `physics` library over `nspire-physics`, with TI's argument checks.
//!
//! Lua values that belong to an object (its data, its functions, the objects it uses) are its user values, not
//! references from Rust: so Lua collects a scene that nobody uses any more, circles in it or not.

use std::cell::Cell;
use std::convert::identity;
use std::ffi::c_void;
use std::rc::Rc;

use mlua::{
	AnyUserData, Error, Function, IntoLua, IntoLuaMulti, LightUserData, Lua, MultiValue, Result, Table,
	UserDataRegistry, Value,
};
use nspire_physics::{
	Arbiter, Bb, Body, Budget, Constraint, Hit, Hooks, Kind, MAX_VERTICES, Shape, ShapeKind, Space, Vect,
	moment_for_box, moment_for_circle, moment_for_poly, moment_for_segment,
};

use crate::host::{fail, in_time};

/// Memory for the objects of all scenes, beside the Lua heap.
const MEMORY: usize = 32 << 20;
/// With less left, Lua first collects the objects that nobody uses any more: it does not count their memory itself.
const SPARE: usize = 1 << 20;
/// Work of a scene between two looks at the clock.
const WORK: usize = 4096;

// The numbers of the user values. An object has its data in 1.
const DATA: usize = 1;
/// Of a shape: the body it was made with. Of a constraint: the first one; the second one is in 3.
const BODY: usize = 2;
const BODY_B: usize = 3;
/// Of a body: its functions.
const VELOCITY: usize = 2;
const POSITION: usize = 3;
/// Of a space: what is in it, the handler tables, and the functions to call after a step.
const KEPT: usize = 2;
const HANDLERS: usize = 3;
const AFTER: usize = 4;

struct V(Cell<Vect>);
struct B(Cell<Bb>);
struct ShapeOf<const CLASS: usize>(Rc<Shape>);
struct JointOf<const CLASS: usize>(Rc<Constraint>);

fn v(v: Vect) -> V {
	V(Cell::new(v))
}

fn b(bb: Bb) -> B {
	B(Cell::new(bb))
}

impl IntoLua for V {
	fn into_lua(self, lua: &Lua) -> Result<Value> {
		lua.create_any_userdata(self).map(Value::UserData)
	}
}

impl IntoLua for B {
	fn into_lua(self, lua: &Lua) -> Result<Value> {
		lua.create_any_userdata(self).map(Value::UserData)
	}
}

/// What the functions share.
struct Lib {
	budget: Rc<Budget>,
	/// With less left of the budget, Lua collects first.
	collect_at: Cell<usize>,
	/// The Lua object of each body and shape, by address; it holds none of them.
	objects: Table,
	/// The metatable of a segment query's result.
	hit: Table,
}

fn key<T>(object: &Rc<T>) -> LightUserData {
	LightUserData(Rc::as_ptr(object).cast_mut().cast::<c_void>())
}

impl Lib {
	/// The Lua object of a body or shape; nil for the static body.
	fn object<T>(&self, object: &Rc<T>) -> Result<Value> {
		self.objects.raw_get(key(object))
	}

	fn hit(&self, lua: &Lua, hit: &Hit) -> Result<Table> {
		let t = lua.create_table()?;
		t.raw_set("shape", self.object(&hit.shape)?)?;
		t.raw_set("t", hit.t)?;
		t.raw_set("n", v(hit.n))?;
		t.set_metatable(Some(self.hit.clone()))?;
		Ok(t)
	}
}

/// The arguments of a call. They count from 1, and a method's object is the first.
struct Args<'a> {
	lua: &'a Lua,
	lib: &'a Rc<Lib>,
	v: MultiValue,
}

impl Args<'_> {
	fn at(&self, n: usize) -> Value {
		self.v.get(n - 1).cloned().unwrap_or(Value::Nil)
	}

	/// The object itself, which most methods that change it return.
	fn me(&self) -> Value {
		self.at(1)
	}

	/// An error about an argument, in the words of Lua's own library.
	fn error(&self, n: usize, why: &str) -> Error {
		let named = self.lua.inspect_stack(0, |d| {
			let names = d.names();
			(names.name.map(|n| n.into_owned()), names.name_what == Some("method"))
		});
		let (name, method) = named.unwrap_or_default();
		let name = name.unwrap_or_else(|| "?".into());
		let n = if method { n - 1 } else { n };
		fail(
			self.lua,
			&match n {
				0 => format!("calling '{name}' on bad self ({why})"),
				_ => format!("bad argument #{n} to '{name}' ({why})"),
			},
		)
	}

	fn expected(&self, n: usize, what: &str) -> Error {
		let got = self.v.get(n - 1).map_or("no value", type_name);
		self.error(n, &format!("{what} expected, got {got}"))
	}

	fn num(&self, n: usize) -> Result<f64> {
		self.lua
			.coerce_number(self.at(n))?
			.ok_or_else(|| self.expected(n, "number"))
	}

	fn int(&self, n: usize) -> Result<i32> {
		Ok(self.num(n)? as i64 as i32)
	}

	fn unsigned(&self, n: usize) -> Result<u32> {
		Ok(self.num(n)? as i64 as u32)
	}

	fn flag(&self, n: usize) -> bool {
		!matches!(self.at(n), Value::Nil | Value::Boolean(false))
	}

	fn vect(&self, n: usize) -> Result<Vect> {
		let found = borrow(&self.at(n), |v: &V| v.0.get());
		found.ok_or_else(|| self.expected(n, "TI.cpVect"))
	}

	fn bb(&self, n: usize) -> Result<Bb> {
		let found = borrow(&self.at(n), |b: &B| b.0.get());
		found.ok_or_else(|| self.expected(n, "TI.cpBB"))
	}

	fn body(&self, n: usize) -> Result<Rc<Body>> {
		borrow(&self.at(n), Rc::clone).ok_or_else(|| self.expected(n, "TI.cpBody"))
	}

	fn body_or_nil(&self, n: usize) -> Result<Option<Rc<Body>>> {
		if self.at(n).is_nil() {
			Ok(None)
		} else {
			self.body(n).map(Some)
		}
	}

	fn space(&self, n: usize) -> Result<Rc<Space>> {
		borrow(&self.at(n), Rc::clone).ok_or_else(|| self.expected(n, "TI.cpSpace"))
	}

	fn arbiter(&self, n: usize) -> Result<Rc<Arbiter>> {
		borrow(&self.at(n), Rc::clone).ok_or_else(|| self.expected(n, "TI.cpArbiter"))
	}

	fn shape(&self, n: usize) -> Result<Rc<Shape>> {
		shape(&self.at(n)).ok_or_else(|| self.expected(n, "shape"))
	}

	fn joint(&self, n: usize) -> Result<Rc<Constraint>> {
		joint(&self.at(n)).ok_or_else(|| self.expected(n, "constraint"))
	}

	fn function(&self, n: usize) -> Result<Function> {
		match self.at(n) {
			Value::Function(f) => Ok(f),
			_ => Err(self.expected(n, "function")),
		}
	}

	/// A list of at least three vectors.
	fn corners(&self, n: usize, most: usize) -> Result<Vec<Vect>> {
		let Value::Table(t) = self.at(n) else {
			return Err(self.expected(n, "table"));
		};
		let len = t.raw_len();
		if len < 3 || len > most {
			return Err(self.error(n, &format!("number of vertices must be >= 3 and <= {most}")));
		}
		let corner = |i| {
			let c: Value = t.raw_get(i)?;
			let why = || format!("TI.cpVect expected, got {}", type_name(&c));
			borrow(&c, |v: &V| v.0.get()).ok_or_else(|| self.error(n, &why()))
		};
		(1..=len).map(corner).collect()
	}

	/// The user values of an argument that is known to be an object.
	fn values(&self, n: usize) -> Result<AnyUserData> {
		match self.at(n) {
			Value::UserData(u) => Ok(u),
			_ => Err(self.expected(n, "userdata")),
		}
	}

	fn make_room(&self) -> Result<()> {
		let Lib { budget, collect_at, .. } = &**self.lib;
		if budget.left() < collect_at.get() {
			self.lua.gc_collect()?;
			in_time(self.lua)?;
		}
		// A scene that is large itself is not searched again for each object.
		if budget.left() < collect_at.get() || budget.left() > 2 * SPARE {
			collect_at.set(SPARE.min(budget.left() / 2));
		}
		Ok(())
	}

	fn make<T>(&self, new: impl FnOnce(&Rc<Budget>) -> Option<Rc<T>>) -> Result<Rc<T>> {
		self.make_room()?;
		new(&self.lib.budget).ok_or_else(|| full(self.lua))
	}

	/// A new Lua object with the body at argument 2 in its user values.
	fn with_body<T: 'static>(&self, object: T) -> Result<AnyUserData> {
		let u = self.lua.create_any_userdata(object)?;
		if !self.at(2).is_nil() {
			u.set_nth_user_value(BODY, self.at(2))?;
		}
		Ok(u)
	}

	fn new_shape<const CLASS: usize>(&self, kind: ShapeKind) -> Result<AnyUserData> {
		let body = self.body_or_nil(2)?;
		let shape = self.make(|budget| Shape::new(budget, body, kind))?;
		let address = key(&shape);
		let u = self.with_body(ShapeOf::<CLASS>(shape))?;
		self.lib.objects.raw_set(address, &u)?;
		Ok(u)
	}

	fn new_joint<const CLASS: usize>(&self, new: NewKind) -> Result<AnyUserData> {
		let (one, two) = (self.body_or_nil(2)?, self.body_or_nil(3)?);
		let kind = new(self, one.as_ref(), two.as_ref())?;
		let joint = self.make(|budget| Constraint::new(budget, one, two, kind))?;
		let u = self.with_body(JointOf::<CLASS>(joint))?;
		if !self.at(3).is_nil() {
			u.set_nth_user_value(BODY_B, self.at(3))?;
		}
		Ok(u)
	}

	fn calls(&self) -> Result<Calls<'_>> {
		self.make_room()?;
		Ok(Calls {
			lua: self.lua,
			lib: self.lib,
			space: self.values(1)?,
			work: Cell::new(WORK),
		})
	}

	/// The space at 1, when a callback of its own does not forbid the change.
	fn open_space(&self) -> Result<Rc<Space>> {
		let space = self.space(1)?;
		if space.is_locked() {
			// Spelled as TI spells it.
			let why = "cannot add or remove a shape, body, or constaint from this callback";
			return Err(fail(self.lua, why));
		}
		Ok(space)
	}

	/// The space at 1 keeps the Lua object at 2 while it uses it.
	fn keep(&self, yes: bool) -> Result<()> {
		table_at(self.lua, &self.values(1)?, KEPT)?.raw_set(self.at(2), yes.then_some(true))
	}
}

/// Reads the arguments of a constraint of one kind between two bodies.
type NewKind = fn(&Args, Option<&Rc<Body>>, Option<&Rc<Body>>) -> Result<Kind>;

fn borrow<T: 'static, R>(value: &Value, f: impl FnOnce(&T) -> R) -> Option<R> {
	value.as_userdata()?.borrow_scoped(f).ok()
}

fn type_name(value: &Value) -> &'static str {
	// The scripts' Lua has one kind of number.
	if value.is_integer() {
		"number"
	} else {
		value.type_name()
	}
}

fn shape(u: &Value) -> Option<Rc<Shape>> {
	borrow(u, |s: &ShapeOf<0>| s.0.clone())
		.or_else(|| borrow(u, |s: &ShapeOf<1>| s.0.clone()))
		.or_else(|| borrow(u, |s: &ShapeOf<2>| s.0.clone()))
}

fn joint(u: &Value) -> Option<Rc<Constraint>> {
	fn of<const CLASS: usize>(u: &Value) -> Option<Rc<Constraint>> {
		borrow(u, |j: &JointOf<CLASS>| j.0.clone())
	}
	let classes = [
		of::<0>, of::<1>, of::<2>, of::<3>, of::<4>, of::<5>, of::<6>, of::<7>, of::<8>, of::<9>,
	];
	classes.iter().find_map(|of| of(u))
}

/// The table in a user value, made when it is not there.
fn table_at(lua: &Lua, u: &AnyUserData, n: usize) -> Result<Table> {
	if let Some(t) = u.nth_user_value(n)? {
		return Ok(t);
	}
	let t = lua.create_table()?;
	u.set_nth_user_value(n, &t)?;
	Ok(t)
}

fn full(lua: &Lua) -> Error {
	fail(lua, "memory exhausted, script stopped")
}

fn fits(a: &Args, fits: bool) -> Result<Value> {
	if fits { Ok(a.me()) } else { Err(full(a.lua)) }
}

/// The name of a pair of collision types in the table of handlers.
fn types_key((a, b): (u32, u32)) -> String {
	format!("{} {}", a.min(b), a.max(b))
}

/// Calls the script while a space works.
struct Calls<'a> {
	lua: &'a Lua,
	lib: &'a Lib,
	space: AnyUserData,
	/// Work since the last look at the clock.
	work: Cell<usize>,
}

impl Calls<'_> {
	/// What the script's handler answers; `None` without one.
	fn handler(&self, name: &str, types: (u32, u32), arb: &Rc<Arbiter>) -> Result<Option<Value>> {
		let handlers: Option<Table> = self.space.nth_user_value(HANDLERS)?;
		let table = handlers.map(|h| h.raw_get::<Option<Table>>(types_key(types)));
		let Some(table) = table.transpose()?.flatten() else {
			return Ok(None);
		};
		let Value::Function(f) = table.get(name)? else {
			return Ok(None);
		};
		let arb = self.lua.create_any_userdata(arb.clone())?;
		f.call((arb, &self.space, table)).map(Some)
	}

	/// A body's object and its function; `None` when the script took it away.
	fn body(&self, body: &Rc<Body>, n: usize) -> Result<Option<(AnyUserData, Function)>> {
		let Value::UserData(u) = self.lib.object(body)? else {
			return Ok(None);
		};
		Ok(u.nth_user_value::<Option<Function>>(n)?.map(|f| (u, f)))
	}
}

impl Hooks for Calls<'_> {
	type Error = Error;

	fn tick(&self, work: usize) -> Result<()> {
		let sum = self.work.get().saturating_add(work);
		self.work.set(if sum < WORK { sum } else { 0 });
		if sum < WORK { Ok(()) } else { in_time(self.lua) }
	}

	fn full(&self) -> Error {
		full(self.lua)
	}

	fn begin(&self, types: (u32, u32), arb: &Rc<Arbiter>) -> Result<bool> {
		let answer = self.handler("begin", types, arb)?;
		Ok(answer.is_none_or(|a| !matches!(a, Value::Nil | Value::Boolean(false))))
	}

	fn pre_solve(&self, types: (u32, u32), arb: &Rc<Arbiter>) -> Result<bool> {
		let answer = self.handler("preSolve", types, arb)?;
		Ok(answer.is_none_or(|a| !matches!(a, Value::Nil | Value::Boolean(false))))
	}

	fn post_solve(&self, types: (u32, u32), arb: &Rc<Arbiter>) -> Result<()> {
		self.handler("postSolve", types, arb).map(|_| ())
	}

	fn separate(&self, types: (u32, u32), arb: &Rc<Arbiter>) -> Result<()> {
		self.handler("separate", types, arb).map(|_| ())
	}

	fn velocity(&self, body: &Rc<Body>, gravity: Vect, damping: f64, dt: f64) -> Result<()> {
		match self.body(body, VELOCITY)? {
			Some((u, f)) => f.call((u, v(gravity), damping, dt)),
			None => {
				body.update_velocity(gravity, damping, dt);
				Ok(())
			}
		}
	}

	fn position(&self, body: &Rc<Body>, dt: f64) -> Result<()> {
		match self.body(body, POSITION)? {
			Some((u, f)) => f.call((u, dt)),
			None => {
				body.update_position(dt);
				Ok(())
			}
		}
	}
}

/// An object that a method can be called on.
trait Object: Sized + 'static {
	fn arg(a: &Args, n: usize) -> Result<Rc<Self>>;
}

/// A value that an object keeps for the script.
trait Plain: Copy + 'static {
	fn arg(a: &Args, n: usize) -> Result<Self>;
	fn out(self) -> impl IntoLua + 'static;
}

macro_rules! arguments {
	($($object:ty: $get:ident),*; $($plain:ty: $read:ident $out:expr),*) => {
		$(impl Object for $object {
			fn arg(a: &Args, n: usize) -> Result<Rc<Self>> {
				a.$get(n)
			}
		})*
		$(impl Plain for $plain {
			fn arg(a: &Args, n: usize) -> Result<Self> {
				a.$read(n)
			}
			fn out(self) -> impl IntoLua + 'static {
				$out(self)
			}
		})*
	};
}
arguments!(Shape: shape, Constraint: joint, Arbiter: arbiter, Space: space;
	f64: num identity, i32: int identity, u32: unsigned identity, Vect: vect v);

/// A table of functions.
struct Class<'a> {
	lua: &'a Lua,
	lib: &'a Rc<Lib>,
	table: Table,
}

impl<'a> Class<'a> {
	/// The methods of a type. Calling the table makes an object, so the constructor's own arguments count from 2.
	fn new<T: 'static, R: IntoLuaMulti>(
		lua: &'a Lua,
		lib: &'a Rc<Lib>,
		(module, name): (&Table, &str),
		new: impl Fn(&Args) -> Result<R> + 'static,
	) -> Result<Class<'a>> {
		Class::with::<T, R>(lua, lib, (module, name), new, |_| ())
	}

	/// The same for a type with operators.
	fn with<T: 'static, R: IntoLuaMulti>(
		lua: &'a Lua,
		lib: &'a Rc<Lib>,
		(module, name): (&Table, &str),
		new: impl Fn(&Args) -> Result<R> + 'static,
		more: impl FnOnce(&mut UserDataRegistry<T>),
	) -> Result<Class<'a>> {
		let class = Class::of::<T>(lua, lib, &format!("TI.cp{name}"), more)?;
		let meta = lua.create_table()?;
		meta.raw_set("__call", class.function(new)?)?;
		class.table.set_metatable(Some(meta))?;
		module.raw_set(name, &class.table)?;
		Ok(class)
	}

	/// The methods of a type that a script cannot make.
	fn of<T: 'static>(
		lua: &'a Lua,
		lib: &'a Rc<Lib>,
		name: &str,
		more: impl FnOnce(&mut UserDataRegistry<T>),
	) -> Result<Class<'a>> {
		let table = lua.create_table()?;
		let (index, name) = (table.clone(), name.to_owned());
		lua.register_userdata_type::<T>(|r| {
			use mlua::UserDataFields;
			r.add_meta_field("__name", name);
			r.add_meta_field("__index", index);
			more(r);
		})?;
		Ok(Class { lua, lib, table })
	}

	fn function<R: IntoLuaMulti>(&self, f: impl Fn(&Args) -> Result<R> + 'static) -> Result<Function> {
		let lib = self.lib.clone();
		self.lua
			.create_function(move |lua, v: MultiValue| f(&Args { lua, lib: &lib, v }))
	}

	fn def<R: IntoLuaMulti>(&self, name: &str, f: impl Fn(&Args) -> Result<R> + 'static) -> Result<()> {
		self.table.raw_set(name, self.function(f)?)
	}

	/// The two methods for a value of an object, such as `friction` and `setFriction`.
	fn value<O: Object, T: Plain>(&self, name: &str, cell: fn(&O) -> Option<&Cell<T>>) -> Result<()> {
		self.def(name, move |a| {
			let object = O::arg(a, 1)?;
			let found = cell(&object).map(|c| c.get().out());
			found.ok_or_else(|| a.expected(1, "constraint"))
		})?;
		let (first, rest) = name.split_at(1);
		self.def(&format!("set{}{rest}", first.to_uppercase()), move |a| {
			let object = O::arg(a, 1)?;
			let cell = cell(&object).ok_or_else(|| a.expected(1, "constraint"))?;
			cell.set(T::arg(a, 2)?);
			Ok(a.me())
		})
	}

	/// `data` and `setData`.
	fn data(&self) -> Result<()> {
		self.def("data", |a| a.values(1)?.nth_user_value::<Value>(DATA))?;
		self.def("setData", |a| {
			a.values(1)?.set_nth_user_value(DATA, a.at(2))?;
			Ok(a.me())
		})
	}
}

/// The module.
pub(crate) fn module(lua: &Lua) -> Result<Table> {
	let weak = lua.create_table()?;
	weak.raw_set("__mode", "v")?;
	let lib = Rc::new(Lib {
		budget: Budget::new(MEMORY),
		collect_at: Cell::new(SPARE),
		objects: lua.create_table()?,
		hit: lua.create_table()?,
	});
	lib.objects.set_metatable(Some(weak))?;
	let module = lua.create_table()?;
	misc(lua, &lib, &module)?;
	vect(lua, &lib, &module)?;
	bounds(lua, &lib, &module)?;
	bodies(lua, &lib, &module)?;
	shapes(lua, &lib, &module)?;
	joints(lua, &lib, &module)?;
	arbiters(lua, &lib)?;
	spaces(lua, &lib, &module)?;
	Ok(module)
}

fn misc(lua: &Lua, lib: &Rc<Lib>, module: &Table) -> Result<()> {
	let table = lua.create_table()?;
	module.raw_set("misc", &table)?;
	let c = Class { lua, lib, table };
	c.def("INFINITY", |_| Ok(f64::INFINITY))?;
	c.def("momentForBox", |a| Ok(moment_for_box(a.num(1)?, a.num(2)?, a.num(3)?)))?;
	c.def("momentForCircle", |a| {
		Ok(moment_for_circle(a.num(1)?, a.num(2)?, a.num(3)?, a.vect(4)?))
	})?;
	c.def("momentForPoly", |a| {
		Ok(moment_for_poly(a.num(1)?, &a.corners(2, 50)?, a.vect(3)?))
	})?;
	c.def("momentForSegment", |a| {
		Ok(moment_for_segment(a.num(1)?, a.vect(2)?, a.vect(3)?))
	})?;

	let c = Class {
		table: lua.create_table()?,
		..c
	};
	lib.hit.raw_set("__index", &c.table)?;
	fn part(a: &Args) -> Result<(f64, Vect, Vect)> {
		let Value::Table(info) = a.at(1) else {
			return Err(a.expected(1, "table"));
		};
		let (from, to) = (a.vect(2)?, a.vect(3)?);
		match info.get("t")? {
			Value::Number(t) => Ok((t, from, to)),
			Value::Integer(t) => Ok((t as f64, from, to)),
			_ => {
				let why = "expected SegmentQueryInfo to contain numeric field \"t\"";
				Err(fail(a.lua, why))
			}
		}
	}
	c.def("hitPoint", |a| part(a).map(|(t, from, to)| v(from.lerp(to, t))))?;
	c.def("hitDist", |a| part(a).map(|(t, from, to)| from.dist(to) * t))
}

fn vect(lua: &Lua, lib: &Rc<Lib>, module: &Table) -> Result<()> {
	fn change(a: &Args, f: impl FnOnce(&mut Vect)) -> Result<Value> {
		let mut to = a.vect(1)?;
		f(&mut to);
		borrow(&a.me(), |v: &V| v.0.set(to));
		Ok(a.me())
	}
	let new = |a: &Args| {
		Ok(v(match a.v.len() - 1 {
			1 => match a.lua.coerce_number(a.at(2))? {
				Some(angle) => Vect::for_angle(angle),
				None => a.vect(2)?,
			},
			2 => Vect {
				x: a.num(2)?,
				y: a.num(3)?,
			},
			_ => Vect::ZERO,
		}))
	};
	let c = Class::with::<V, _>(lua, lib, (module, "Vect"), new, |r| {
		use mlua::UserDataMethods;
		let mut operator = |name: &str, f: fn(&Args) -> Result<Value>| {
			let lib = lib.clone();
			r.add_meta_function(name, move |lua, v: MultiValue| f(&Args { lua, lib: &lib, v }));
		};
		operator("__add", |a| v(a.vect(1)? + a.vect(2)?).into_lua(a.lua));
		operator("__sub", |a| v(a.vect(1)? - a.vect(2)?).into_lua(a.lua));
		operator("__unm", |a| v(-a.vect(1)?).into_lua(a.lua));
		operator("__eq", |a| Ok(Value::Boolean(a.vect(1)? == a.vect(2)?)));
	})?;
	let to_vect = |name: &str, f: fn(Vect) -> Vect| c.def(name, move |a| Ok(v(f(a.vect(1)?))));
	let to_num = |name: &str, f: fn(Vect) -> f64| c.def(name, move |a| Ok(f(a.vect(1)?)));
	let two_to_vect = |name: &str, f: fn(Vect, Vect) -> Vect| c.def(name, move |a| Ok(v(f(a.vect(1)?, a.vect(2)?))));
	let two_to_num = |name: &str, f: fn(Vect, Vect) -> f64| c.def(name, move |a| Ok(f(a.vect(1)?, a.vect(2)?)));
	let part_way =
		|name: &str, f: fn(Vect, Vect, f64) -> Vect| c.def(name, move |a| Ok(v(f(a.vect(1)?, a.vect(2)?, a.num(3)?))));
	to_num("x", |v| v.x)?;
	to_num("y", |v| v.y)?;
	to_num("length", Vect::length)?;
	to_num("lengthsq", Vect::length_sq)?;
	to_num("toangle", Vect::angle)?;
	to_vect("neg", |v| -v)?;
	to_vect("normalize", Vect::normalize)?;
	to_vect("normalizeSafe", Vect::normalize_safe)?;
	to_vect("perp", Vect::perp)?;
	to_vect("rperp", Vect::rperp)?;
	two_to_num("cross", Vect::cross)?;
	two_to_num("dist", Vect::dist)?;
	two_to_num("distsq", Vect::dist_sq)?;
	two_to_num("dot", Vect::dot)?;
	two_to_vect("add", |a, b| a + b)?;
	two_to_vect("sub", |a, b| a - b)?;
	two_to_vect("project", Vect::project)?;
	two_to_vect("rotate", Vect::rotate)?;
	two_to_vect("unrotate", Vect::unrotate)?;
	part_way("lerp", Vect::lerp)?;
	part_way("lerpconst", Vect::lerp_const)?;
	part_way("slerp", Vect::slerp)?;
	part_way("slerpconst", Vect::slerp_const)?;
	c.def("clamp", |a| Ok(v(a.vect(1)?.clamp(a.num(2)?))))?;
	c.def("mult", |a| Ok(v(a.vect(1)? * a.num(2)?)))?;
	c.def("eql", |a| Ok(a.vect(1)? == a.vect(2)?))?;
	c.def("near", |a| Ok(a.vect(1)?.near(a.vect(2)?, a.num(3)?)))?;
	c.def("setx", |a| {
		let x = a.num(2)?;
		change(a, |v| v.x = x)
	})?;
	c.def("sety", |a| {
		let y = a.num(2)?;
		change(a, |v| v.y = y)
	})
}

fn bounds(lua: &Lua, lib: &Rc<Lib>, module: &Table) -> Result<()> {
	let new = |a: &Args| {
		Ok(b(Bb {
			l: a.num(2)?,
			b: a.num(3)?,
			r: a.num(4)?,
			t: a.num(5)?,
		}))
	};
	let c = Class::new::<B, _>(lua, lib, (module, "BB"), new)?;
	type Edge = fn(&mut Bb) -> &mut f64;
	for (name, edge) in [
		("l", (|b| &mut b.l) as Edge),
		("b", |b| &mut b.b),
		("r", |b| &mut b.r),
		("t", |b| &mut b.t),
	] {
		c.def(name, move |a| Ok(*edge(&mut a.bb(1)?)))?;
		c.def(&format!("set{name}"), move |a| {
			let mut bb = a.bb(1)?;
			*edge(&mut bb) = a.num(2)?;
			borrow(&a.me(), |b: &B| b.0.set(bb));
			Ok(a.me())
		})?;
	}
	c.def("intersects", |a| Ok(a.bb(1)?.intersects(a.bb(2)?)))?;
	c.def("containsBB", |a| Ok(a.bb(1)?.contains(a.bb(2)?)))?;
	c.def("containsVect", |a| Ok(a.bb(1)?.contains_vect(a.vect(2)?)))?;
	c.def("expand", |a| Ok(b(a.bb(1)?.expand(a.vect(2)?))))?;
	c.def("merge", |a| Ok(b(a.bb(1)?.merge(a.bb(2)?))))?;
	c.def("clampVect", |a| Ok(v(a.bb(1)?.clamp_vect(a.vect(2)?))))?;
	c.def("wrapVect", |a| Ok(v(a.bb(1)?.wrap_vect(a.vect(2)?))))
}

fn bodies(lua: &Lua, lib: &Rc<Lib>, module: &Table) -> Result<()> {
	let new = |a: &Args| {
		let (mass, moment) = (a.num(2)?, a.num(3)?);
		let body = a.make(|budget| Body::new(budget, mass, moment))?;
		let address = key(&body);
		let u = a.lua.create_any_userdata(body)?;
		a.lib.objects.raw_set(address, &u)?;
		Ok(u)
	};
	let c = Class::new::<Rc<Body>, _>(lua, lib, (module, "Body"), new)?;
	let num = |name: &str, f: fn(&Body) -> f64| c.def(name, move |a| Ok(f(&*a.body(1)?)));
	let vector = |name: &str, f: fn(&Body) -> Vect| c.def(name, move |a| Ok(v(f(&*a.body(1)?))));
	let set = |name: &str, f: fn(&Rc<Body>, f64)| {
		c.def(name, move |a| {
			f(&a.body(1)?, a.num(2)?);
			Ok(a.me())
		})
	};
	let set_vector = |name: &str, f: fn(&Rc<Body>, Vect)| {
		c.def(name, move |a| {
			f(&a.body(1)?, a.vect(2)?);
			Ok(a.me())
		})
	};
	let push = |name: &str, f: fn(&Body, Vect, Vect)| {
		c.def(name, move |a| {
			f(&*a.body(1)?, a.vect(2)?, a.vect(3)?);
			Ok(a.me())
		})
	};
	num("mass", Body::mass)?;
	num("moment", Body::moment)?;
	num("angle", Body::angle)?;
	num("angVel", |b| b.w.get())?;
	num("torque", |b| b.t.get())?;
	num("vLimit", |b| b.v_limit.get())?;
	num("wLimit", |b| b.w_limit.get())?;
	num("kineticEnergy", Body::kinetic_energy)?;
	vector("pos", |b| b.p.get())?;
	vector("vel", |b| b.v.get())?;
	vector("force", |b| b.f.get())?;
	vector("rot", Body::rot)?;
	c.def("isRogue", |a| Ok(a.body(1)?.is_rogue()))?;
	c.def("isSleeping", |a| Ok(a.body(1)?.is_sleeping()))?;
	c.def("local2World", |a| Ok(v(a.body(1)?.local_to_world(a.vect(2)?))))?;
	c.def("world2Local", |a| Ok(v(a.body(1)?.world_to_local(a.vect(2)?))))?;
	set("setMass", |b, x| b.set_mass(x))?;
	set("setMoment", |b, x| b.set_moment(x))?;
	set("setAngle", |b, x| b.set_angle(x))?;
	set("setVLimit", |b, x| b.v_limit.set(x))?;
	set("setWLimit", |b, x| b.w_limit.set(x))?;
	set("updatePosition", |b, x| b.update_position(x))?;
	set("setAngVel", |b, x| {
		b.activate();
		b.w.set(x);
	})?;
	set("setTorque", |b, x| {
		b.activate();
		b.t.set(x);
	})?;
	set_vector("setPos", |b, x| {
		b.activate();
		b.p.set(x);
	})?;
	set_vector("setVel", |b, x| {
		b.activate();
		b.v.set(x);
	})?;
	set_vector("setForce", |b, x| {
		b.activate();
		b.f.set(x);
	})?;
	push("applyForce", Body::apply_force)?;
	push("applyImpulse", Body::apply_impulse)?;
	c.def("updateVelocity", |a| {
		a.body(1)?.update_velocity(a.vect(2)?, a.num(3)?, a.num(4)?);
		Ok(a.me())
	})?;
	c.def("activate", |a| {
		a.body(1)?.activate();
		Ok(a.me())
	})?;
	c.def("resetForces", |a| {
		a.body(1)?.reset_forces();
		Ok(a.me())
	})?;
	let hook = |name: &str, n: usize, on: fn(&Body) -> &Cell<bool>| {
		c.def(name, move |a| {
			let body = a.body(1)?;
			let f = match a.at(2) {
				Value::Function(f) => Some(f),
				Value::Nil if a.v.len() > 1 => None,
				_ => return Err(a.error(2, "expected function or nil")),
			};
			on(&body).set(f.is_some());
			a.values(1)?.set_nth_user_value(n, f)?;
			Ok(a.me())
		})
	};
	hook("setVelocityFunc", VELOCITY, |b| &b.velocity_hook)?;
	hook("setPositionFunc", POSITION, |b| &b.position_hook)?;
	let sleep = |a: &Args| {
		let body = a.body(1)?;
		let group = a.body_or_nil(2)?;
		let space = body
			.space()
			.ok_or_else(|| a.error(1, "expected body to be in a space"))?;
		if space.is_locked() {
			return Err(fail(a.lua, "cannot sleep during a query or callback"));
		}
		if group.as_ref().is_some_and(|g| !g.is_sleeping()) {
			return Err(a.error(2, "expected group to be sleeping"));
		}
		space.put_to_sleep(&body, group.as_ref());
		Ok(a.me())
	};
	c.def("sleep", move |a| {
		sleep(&Args {
			v: a.v.iter().take(1).cloned().collect(),
			..*a
		})
	})?;
	c.def("sleepWithGroup", sleep)?;
	c.data()
}

fn shapes(lua: &Lua, lib: &Rc<Lib>, module: &Table) -> Result<()> {
	let new = |a: &Args| {
		let (r, offset) = (a.num(3)?, a.vect(4)?);
		a.new_shape::<0>(ShapeKind::circle(offset, r))
	};
	let c = Class::new::<ShapeOf<0>, _>(lua, lib, (module, "CircleShape"), new)?;
	common(&c)?;
	c.def("offset", |a| match a.shape(1)?.kind {
		ShapeKind::Circle { c, .. } => Ok(v(c)),
		_ => Err(a.expected(1, "TI.cpCircleShape")),
	})?;
	c.def("radius", |a| match a.shape(1)?.kind {
		ShapeKind::Circle { r, .. } => Ok(r),
		_ => Err(a.expected(1, "TI.cpCircleShape")),
	})?;

	let new = |a: &Args| {
		let (from, to, r) = (a.vect(3)?, a.vect(4)?, a.num(5)?);
		a.new_shape::<1>(ShapeKind::segment(from, to, r))
	};
	let c = Class::new::<ShapeOf<1>, _>(lua, lib, (module, "SegmentShape"), new)?;
	common(&c)?;
	let vector = |name: &str, i: usize| {
		c.def(name, move |a| match a.shape(1)?.kind {
			ShapeKind::Segment { a, b, n, .. } => Ok(v([a, b, n][i])),
			_ => Err(a.expected(1, "TI.cpSegmentShape")),
		})
	};
	vector("a", 0)?;
	vector("b", 1)?;
	vector("normal", 2)?;
	c.def("radius", |a| match a.shape(1)?.kind {
		ShapeKind::Segment { r, .. } => Ok(r),
		_ => Err(a.expected(1, "TI.cpSegmentShape")),
	})?;

	let new = |a: &Args| {
		a.body_or_nil(2)?;
		let (corners, offset) = (a.corners(3, MAX_VERTICES)?, a.vect(4)?);
		a.new_shape::<2>(ShapeKind::poly(&corners, offset))
	};
	let c = Class::new::<ShapeOf<2>, _>(lua, lib, (module, "PolyShape"), new)?;
	common(&c)?;
	c.def("numVerts", |a| match &a.shape(1)?.kind {
		ShapeKind::Poly(p) => Ok(p.len()),
		_ => Err(a.expected(1, "TI.cpPolyShape")),
	})?;
	c.def("vert", |a| match &a.shape(1)?.kind {
		ShapeKind::Poly(p) => {
			let i = usize::try_from(a.int(2)?.wrapping_sub(1)).ok();
			Ok(i.and_then(|i| p.get(i)).map(|c| v(c.v)))
		}
		_ => Err(a.expected(1, "TI.cpPolyShape")),
	})?;
	c.def("points", |a| match &a.shape(1)?.kind {
		ShapeKind::Poly(p) => a.lua.create_sequence_from(p.iter().map(|c| v(c.tv.get()))),
		_ => Err(a.expected(1, "TI.cpPolyShape")),
	})
}

/// The methods that all shapes have.
fn common(c: &Class) -> Result<()> {
	c.value("friction", |s: &Shape| Some(&s.u))?;
	c.value("restitution", |s: &Shape| Some(&s.e))?;
	c.value("group", |s: &Shape| Some(&s.group))?;
	c.value("layers", |s: &Shape| Some(&s.layers))?;
	c.value("surfaceV", |s: &Shape| Some(&s.surface_v))?;
	c.value("collisionType", |s: &Shape| Some(&s.collision_type))?;
	c.def("sensor", |a| Ok(a.shape(1)?.sensor.get()))?;
	c.def("setSensor", |a| {
		let shape = a.shape(1)?;
		if a.v.len() < 2 {
			return Err(a.error(2, "value expected"));
		}
		shape.sensor.set(a.flag(2));
		Ok(a.me())
	})?;
	c.def("body", |a| {
		a.shape(1)?;
		a.values(1)?.nth_user_value::<Value>(BODY)
	})?;
	c.def("rawBB", |a| Ok(b(a.shape(1)?.bb())))?;
	c.def("BB", |a| {
		let shape = a.shape(1)?;
		if shape.body().is_none() {
			return Err(a.error(1, "must add static shape to the space first"));
		}
		Ok(b(shape.update()))
	})?;
	c.def("pointQuery", |a| Ok(a.shape(1)?.contains(a.vect(2)?)))?;
	c.def("segmentQuery", |a| {
		let hit = a.shape(1)?.segment_query(a.vect(2)?, a.vect(3)?);
		hit.map(|h| a.lib.hit(a.lua, &h)).transpose()
	})?;
	c.data()
}

fn joints(lua: &Lua, lib: &Rc<Lib>, module: &Table) -> Result<()> {
	fn n(x: f64) -> Cell<f64> {
		Cell::new(x)
	}
	fn at(x: Vect) -> Cell<Vect> {
		Cell::new(x)
	}
	/// Where a point of a body is, or a point of the world without a body.
	fn world(body: Option<&Rc<Body>>, p: Vect) -> Vect {
		body.map_or(p, |b| b.local_to_world(p))
	}
	fn local(body: Option<&Rc<Body>>, p: Vect) -> Vect {
		body.map_or(p, |b| b.world_to_local(p))
	}
	macro_rules! class {
		($class:literal, $name:literal, $kind:ident, $new:expr, [$($vect:ident $vect_name:literal),*], [$($num:ident $num_name:literal),*]) => {{
			let new = |a: &Args| a.new_joint::<$class>($new);
			let c = Class::new::<JointOf<$class>, _>(lua, lib, (module, $name), new)?;
			joint_methods(&c)?;
			$(c.value($vect_name, |c: &Constraint| if let Kind::$kind { $vect, .. } = &c.kind { Some($vect) } else { None })?;)*
			$(c.value($num_name, |c: &Constraint| if let Kind::$kind { $num, .. } = &c.kind { Some($num) } else { None })?;)*
			c
		}};
	}
	class!(0, "PinJoint", Pin, |a, one, two| {
		let (anchr1, anchr2) = (a.vect(4)?, a.vect(5)?);
		Ok(Kind::Pin {
			anchr1: at(anchr1),
			anchr2: at(anchr2),
			dist: n(world(two, anchr2).dist(world(one, anchr1))),
		})
	}, [anchr1 "anchr1", anchr2 "anchr2"], [dist "dist"]);
	class!(1, "SlideJoint", Slide, |a, _, _| Ok(Kind::Slide {
		anchr1: at(a.vect(4)?),
		anchr2: at(a.vect(5)?),
		min: n(a.num(6)?),
		max: n(a.num(7)?),
	}), [anchr1 "anchr1", anchr2 "anchr2"], [min "min", max "max"]);
	class!(2, "PivotJoint", Pivot, |a, one, two| {
		let first = a.vect(4)?;
		let (anchr1, anchr2) = if a.v.len() < 5 {
			(local(one, first), local(two, first))
		} else {
			(first, a.vect(5)?)
		};
		Ok(Kind::Pivot {
			anchr1: at(anchr1),
			anchr2: at(anchr2),
		})
	}, [anchr1 "anchr1", anchr2 "anchr2"], []);
	let c = class!(3, "GrooveJoint", Groove, |a, _, _| Ok(Kind::Groove {
		groove_a: at(a.vect(4)?),
		groove_b: at(a.vect(5)?),
		anchr2: at(a.vect(6)?),
	}), [groove_a "grooveA", groove_b "grooveB", anchr2 "anchr2"], []);
	c.def("grooveN", |a| Ok(v(a.joint(1)?.groove_normal())))?;
	class!(4, "DampedSpring", Spring, |a, _, _| Ok(Kind::Spring {
		anchr1: at(a.vect(4)?),
		anchr2: at(a.vect(5)?),
		rest_length: n(a.num(6)?),
		stiffness: n(a.num(7)?),
		damping: n(a.num(8)?),
	}), [anchr1 "anchr1", anchr2 "anchr2"], [rest_length "restLength", stiffness "stiffness", damping "damping"]);
	class!(5, "DampedRotarySpring", RotarySpring, |a, _, _| Ok(Kind::RotarySpring {
		rest_angle: n(a.num(4)?),
		stiffness: n(a.num(5)?),
		damping: n(a.num(6)?),
	}), [], [rest_angle "restAngle", stiffness "stiffness", damping "damping"]);
	class!(6, "RotaryLimitJoint", RotaryLimit, |a, _, _| Ok(Kind::RotaryLimit {
		min: n(a.num(4)?),
		max: n(a.num(5)?),
	}), [], [min "min", max "max"]);
	class!(7, "RatchetJoint", Ratchet, |a, one, two| {
		let angle = |b: Option<&Rc<Body>>| b.map_or(0.0, |b| b.angle());
		Ok(Kind::Ratchet {
			angle: n(angle(two) - angle(one)),
			phase: n(a.num(4)?),
			ratchet: n(a.num(5)?),
		})
	}, [], [angle "angle", phase "phase", ratchet "ratchet"]);
	class!(8, "GearJoint", Gear, |a, _, _| Ok(Kind::Gear {
		phase: n(a.num(4)?),
		ratio: n(a.num(5)?),
	}), [], [phase "phase", ratio "ratio"]);
	class!(9, "SimpleMotor", Motor, |a, _, _| Ok(Kind::Motor { rate: n(a.num(4)?) }), [], [rate "rate"]);
	Ok(())
}

/// The methods that all constraints have.
fn joint_methods(c: &Class) -> Result<()> {
	for (name, n) in [("bodyA", BODY), ("bodyB", BODY_B)] {
		c.def(name, move |a| {
			a.joint(1)?;
			a.values(1)?.nth_user_value::<Value>(n)
		})?;
	}
	c.value("maxForce", |c: &Constraint| Some(&c.max_force))?;
	c.value("biasCoef", |c: &Constraint| Some(&c.bias_coef))?;
	c.value("maxBias", |c: &Constraint| Some(&c.max_bias))?;
	c.def("impulse", |a| Ok(a.joint(1)?.impulse()))?;
	c.data()
}

fn arbiters(lua: &Lua, lib: &Rc<Lib>) -> Result<()> {
	let c = Class::of::<Rc<Arbiter>>(lua, lib, "TI.cpArbiter", |r| {
		use mlua::UserDataMethods;
		r.add_meta_function("__len", |_, u: Value| {
			Ok(borrow(&u, |a: &Rc<Arbiter>| a.count()).unwrap_or_default())
		});
	})?;
	c.def("a", |a| a.lib.object(&a.arbiter(1)?.shapes().0))?;
	c.def("b", |a| a.lib.object(&a.arbiter(1)?.shapes().1))?;
	c.def("shapes", |a| {
		let (one, two) = a.arbiter(1)?.shapes();
		Ok((a.lib.object(&one)?, a.lib.object(&two)?))
	})?;
	c.def("bodies", |a| {
		let (one, two) = a.arbiter(1)?.bodies();
		Ok((a.lib.object(&one)?, a.lib.object(&two)?))
	})?;
	fn contact(a: &Args) -> Result<Option<(Vect, Vect, f64)>> {
		let arb = a.arbiter(1)?;
		let i = usize::try_from(a.int(2)?.wrapping_sub(1)).ok();
		Ok(i.and_then(|i| arb.contact(i)))
	}
	c.def("point", |a| Ok(contact(a)?.map(|c| v(c.0))))?;
	c.def("normal", |a| Ok(contact(a)?.map(|c| v(c.1))))?;
	c.def("depth", |a| Ok(contact(a)?.map(|c| c.2)))?;
	c.def("isFirstContact", |a| Ok(a.arbiter(1)?.is_first_contact()))?;
	c.def("impulse", |a| Ok(v(a.arbiter(1)?.total_impulse(a.flag(2)))))?;
	c.def("totalImpulse", |a| Ok(v(a.arbiter(1)?.total_impulse(false))))?;
	c.def("totalImpulseWithFriction", |a| Ok(v(a.arbiter(1)?.total_impulse(true))))?;
	c.value("elasticity", |a: &Arbiter| Some(&a.e))?;
	c.value("friction", |a: &Arbiter| Some(&a.u))
}

fn spaces(lua: &Lua, lib: &Rc<Lib>, module: &Table) -> Result<()> {
	let new = |a: &Args| {
		let space = a.make(Space::new)?;
		a.lua.create_any_userdata(space)
	};
	let c = Class::new::<Rc<Space>, _>(lua, lib, (module, "Space"), new)?;
	c.value("damping", |s: &Space| Some(&s.damping))?;
	c.value("idleSpeedThreshold", |s: &Space| Some(&s.idle_speed_threshold))?;
	c.value("sleepTimeThreshold", |s: &Space| Some(&s.sleep_time_threshold))?;
	c.value("iterations", |s: &Space| Some(&s.iterations))?;
	c.value("elasticIterations", |s: &Space| Some(&s.elastic_iterations))?;
	c.value("gravity", |s: &Space| Some(&s.gravity))?;
	c.data()?;

	c.def("addBody", |a| {
		let (space, body) = (a.space(1)?, a.body(2)?);
		if body.is_rogue() {
			a.open_space()?;
			a.keep(true)?;
			space.add_body(&body);
		}
		Ok(a.me())
	})?;
	c.def("removeBody", |a| {
		let body = a.body(2)?;
		a.open_space()?.remove_body(&body);
		a.keep(false)?;
		Ok(a.me())
	})?;
	c.def("addShape", |a| {
		let shape = a.shape(2)?;
		let space = a.open_space()?;
		a.keep(true)?;
		space.add_shape(&shape, &a.calls()?)?;
		Ok(a.me())
	})?;
	c.def("addStaticShape", |a| {
		let shape = a.shape(2)?;
		let space = a.open_space()?;
		a.keep(true)?;
		space.add_static_shape(&shape, &a.calls()?)?;
		Ok(a.me())
	})?;
	for name in ["removeShape", "removeStaticShape"] {
		c.def(name, |a| {
			let shape = a.shape(2)?;
			let space = a.open_space()?;
			a.keep(false)?;
			space.remove_shape(&shape, &a.calls()?)?;
			Ok(a.me())
		})?;
	}
	c.def("addConstraint", |a| {
		let joint = a.joint(2)?;
		let space = a.open_space()?;
		a.keep(true)?;
		space.add_constraint(&joint);
		Ok(a.me())
	})?;
	c.def("removeConstraint", |a| {
		let joint = a.joint(2)?;
		a.open_space()?.remove_constraint(&joint);
		a.keep(false)?;
		Ok(a.me())
	})?;

	c.def("addCollisionHandler", |a| {
		let types = (a.unsigned(2)?, a.unsigned(3)?);
		let Value::Table(table) = a.at(4) else {
			return Err(a.expected(4, "table"));
		};
		let space = a.open_space()?;
		table.set("space", a.me())?;
		table_at(a.lua, &a.values(1)?, HANDLERS)?.raw_set(types_key(types), table)?;
		space.add_handler(types.0, types.1);
		Ok(a.me())
	})?;
	c.def("removeCollisionHandler", |a| {
		let types = (a.unsigned(2)?, a.unsigned(3)?);
		a.open_space()?.remove_handler(types.0, types.1);
		table_at(a.lua, &a.values(1)?, HANDLERS)?.raw_set(types_key(types), Value::Nil)?;
		Ok(a.me())
	})?;
	c.def("addPostStepCallback", |a| {
		a.space(1)?;
		let object = a.at(2);
		if !object.is_userdata() {
			return Err(a.expected(2, "userdata"));
		}
		if a.body(2).is_err() && shape(&object).is_none() && joint(&object).is_none() {
			return Err(a.error(2, "expected a body, shape, or constraint"));
		}
		let f = a.function(3)?;
		let after = table_at(a.lua, &a.values(1)?, AFTER)?;
		// An object has one function a step: the first.
		if after.raw_get::<Value>(&object)?.is_nil() {
			after.raw_set(&object, f)?;
			after.raw_push(object)?;
		}
		Ok(a.me())
	})?;

	c.def("resizeStaticHash", |a| {
		let (dim, count) = (a.num(2)?, a.int(3)?.max(0) as usize);
		fits(a, a.space(1)?.resize_static_hash(dim, count))
	})?;
	c.def("resizeActiveHash", |a| {
		let (dim, count) = (a.num(2)?, a.int(3)?.max(0) as usize);
		fits(a, a.space(1)?.resize_active_hash(dim, count))
	})?;
	c.def("rehashStatic", |a| fits(a, a.space(1)?.rehash_static()))?;
	c.def("rehashShape", |a| {
		let shape = a.shape(2)?;
		fits(a, a.space(1)?.rehash_shape(&shape))
	})?;

	c.def("step", |a| {
		let (space, dt) = (a.space(1)?, a.num(2)?);
		if space.is_locked() || space.is_stepping() {
			return Err(fail(a.lua, "cannot step a space from this callback"));
		}
		space.step(dt, &a.calls()?)?;
		let own = a.values(1)?;
		// The functions may ask for more functions.
		while dt != 0.0
			&& let Some(after) = own.nth_user_value::<Option<Table>>(AFTER)?
		{
			own.set_nth_user_value(AFTER, Value::Nil)?;
			for object in after.sequence_values::<Value>() {
				let object = object?;
				let f: Function = after.raw_get(&object)?;
				f.call::<()>((&own, object))?;
			}
		}
		Ok(a.me())
	})?;

	c.def("pointQuery", |a| {
		let (space, p) = (a.space(1)?, a.vect(2)?);
		let (layers, group, f) = (a.unsigned(3)?, a.unsigned(4)?, a.function(5)?);
		space.point_query(p, layers, group, &a.calls()?, |shape| f.call(a.lib.object(shape)?))
	})?;
	c.def("pointQueryFirst", |a| {
		let (space, p) = (a.space(1)?, a.vect(2)?);
		let (layers, group) = (a.unsigned(3)?, a.unsigned(4)?);
		let mut found = Value::Nil;
		space.point_query(p, layers, group, &a.calls()?, |shape| {
			if !shape.sensor.get() {
				found = a.lib.object(shape)?;
			}
			Ok(())
		})?;
		Ok(found)
	})?;
	c.def("segmentQuery", |a| {
		let (space, ends) = (a.space(1)?, (a.vect(2)?, a.vect(3)?));
		let (layers, group, f) = (a.unsigned(4)?, a.unsigned(5)?, a.function(6)?);
		space.segment_query(ends, layers, group, &a.calls()?, |hit| {
			f.call((a.lib.object(&hit.shape)?, hit.t, v(hit.n)))
		})
	})?;
	c.def("segmentQueryFirst", |a| {
		let (space, ends) = (a.space(1)?, (a.vect(2)?, a.vect(3)?));
		let (layers, group) = (a.unsigned(4)?, a.unsigned(5)?);
		let hit = space.segment_query_first(ends, layers, group, &a.calls()?)?;
		hit.map(|h| a.lib.hit(a.lua, &h)).transpose()
	})
}
