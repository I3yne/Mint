#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
pub mod body;
pub mod build;
pub mod builtins;
pub mod catalog;
pub mod codegen;
pub mod complete;
mod component;
pub mod config;
pub mod data_file;
pub mod diagnostics;
pub mod explain_facts;
pub mod interface_file;
pub mod invariant;
pub mod lexer;
pub mod lints;
pub mod memo;
mod owned;
pub mod packages;
pub mod parser;
pub mod paths;
pub mod plugins;
pub mod project;
pub mod project_loader;
pub mod salvage;
pub mod schema;
pub mod skeleton;

pub mod registry;
pub mod remote;
pub mod remote_backend;
pub mod render;
pub mod replication;
pub mod rojo;
pub mod rojo_sourcemap;
pub mod sides;
pub mod sourcemap;
pub mod storage;
pub mod syntax;

pub mod runtime_assets;

pub mod schedule;
