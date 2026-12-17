//! Runs the steps of a diagram: agents, commands and questions, in the order that its arrows say.
//!
//! Drawing a diagram never comes here. A [`Plan`] says everything a run could do before it does any of it, so that
//! somebody can agree to it first.

mod agents;
mod copy;
mod plan;
mod process;
mod runner;

pub use crate::resolve::Piece;
pub use agents::{Programs, Watch, check_agent};
pub use copy::Copy;
pub use plan::{Action, Agent, Arrow, Plan, Step, plan, read_command};
pub use process::{Processes, find_program};
pub use runner::{Done, Event, Job, Limits, Person, Request, Task, Worker, run};
