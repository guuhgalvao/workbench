//! One module per command group of `wb`: the `clap` types of the group and
//! its handlers.

pub mod admin;
pub mod clean;
pub mod cli;
pub mod composer;
pub mod db;
pub mod dns;
pub mod doctor;
pub mod git;
pub mod git_user;
pub mod java;
pub mod layout;
pub mod mysql;
pub mod new;
pub mod node;
pub mod php;
pub mod php_profile;
pub mod php_versions;
pub mod postgres;
pub mod project;
pub mod python;
pub mod root;
pub mod selfupdate;
pub mod service;
pub mod setup;
pub mod share;
pub mod shell;
pub mod site;
pub mod sqlite;
pub mod system;
pub mod tools;
pub mod transfer;
pub mod web;
pub mod yarn;

use clap::ValueEnum;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OnOff {
    On,
    Off,
}
