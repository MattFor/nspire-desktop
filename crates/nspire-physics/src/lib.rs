//! 2D rigid body physics for the `physics` library of TI-Nspire Lua scripts: a port of Chipmunk 5.3.4, the version that
//! TI's guide names, to safe Rust. Chipmunk is Copyright (c) 2007 Scott Lembcke and Howling Moon Software, under the MIT
//! licence in `LICENSE-THIRD-PARTY`.
//!
//! The arithmetic and the order of the solver are the original's, so a scene moves as it does there. Three things
//! differ: every object is counted against a [`Budget`], a step asks its [`Hooks`] now and then whether it may go on,
//! and a shape larger than the whole grid takes no longer than one as large as the grid.

mod arbiter;
mod body;
mod budget;
mod collision;
mod constraint;
mod grid;
mod shape;
mod space;
mod vect;

pub use arbiter::Arbiter;
pub use body::Body;
pub use budget::Budget;
pub use constraint::{Constraint, Kind};
pub use shape::{Hit, MAX_VERTICES, Shape, ShapeKind, Vertex};
pub use shape::{moment_for_box, moment_for_circle, moment_for_poly, moment_for_segment};
pub use space::{Hooks, Space};
pub use vect::{Bb, Vect};
