// agent-driver
// Copyright (C) 2027 pygoscelis.org
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! Contract definitions (ADR-008): the stable interfaces the daemon core relies on.
//!
//! Every trait the core uses is defined here, while the concrete implementations live in
//! the [`adapters`](crate::adapters) module. This keeps the definitions separate from the
//! supported implementations: new adapters (GitHub issues, Jira tickets, other agents) can
//! be added without touching the core.

pub mod agent;
pub mod input;
pub mod output;
pub mod sandbox;
