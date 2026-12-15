//! Everything a script can do to a publication. Each action is a [`Command`] with an id, a line
//! about it, described parameters and a function; the command line, the window's control channel and
//! the MCP server all run them from here, so one test covers all of them. No command opens a dialog.

mod args;
mod commands;
mod describe;
pub mod macros;

pub use args::{Args, Kind, Param};
pub use commands::COMMANDS;
pub use describe::{commands_json, markdown, object_json, outline};

use pubcraft_core::session::Session;
use serde_json::Value;

/// One action.
pub struct Command {
    pub id: &'static str,
    pub about: &'static str,
    pub params: &'static [Param],
    pub effect: Effect,
    pub run: fn(&mut Session, &Args) -> Result<Value, String>,
}

/// What a command leaves different.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Nothing.
    Reads,
    /// The publication, as one step to undo.
    Changes,
    /// Which publication is open.
    Replaces,
    /// Files on the disk.
    Writes,
}

impl Effect {
    pub fn label(self) -> &'static str {
        match self {
            Self::Reads => "reads",
            Self::Changes => "changes the publication",
            Self::Replaces => "opens another publication",
            Self::Writes => "writes files",
        }
    }
}

pub fn find(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// Run command `id`. Parameters it does not have are refused, so that a misspelt one is noticed.
pub fn run(s: &mut Session, id: &str, args: &Args) -> Result<Value, String> {
    let c = find(id).ok_or_else(|| format!("there is no command called {id}; see `commands`"))?;
    args.check(c.params)?;
    (c.run)(s, args)
}
