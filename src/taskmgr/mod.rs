// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

//! The task manager: a sampler on a thread of its own, and two pages.

pub mod about;
pub mod about_draw;
pub mod calc;
pub mod columns;
pub mod counter;
pub mod details;
pub mod disks;
pub mod draw;
#[cfg(test)]
mod film;
pub mod ending;
pub mod endtask;
pub mod heat;
mod heat_draw;
pub mod hints;
pub mod history;
pub mod holding;
pub mod leaks;
pub mod list;
pub mod network;
pub mod pages;
mod pages_draw;
pub mod parts;
pub mod past;
mod past_draw;
mod performance;
pub mod rules;
pub mod sampler;
pub mod services;
mod settings_draw;
pub mod sockets;
pub mod spoken;
pub mod startup;
pub mod sys;
pub mod table;
pub mod tasks;
pub mod threads;
pub mod usage;
pub mod view;
pub mod wire;
pub mod words;
