//! The luau-lsp proxy. Filled in by M4; until then every hook is a no-op.
use super::server::Server;
use mint_core::build::Check;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

pub enum Event {}

pub struct Proxy;

impl Proxy {
    pub fn new(_root: &Path) -> Self {
        Self
    }
    pub fn stop(&mut self) {}
    pub fn deadline(&self) -> Option<Instant> {
        None
    }
    pub fn busy(&self) -> bool {
        false
    }
    pub fn state(&self) -> &'static str {
        "off"
    }
}

impl Server {
    pub(super) fn luau_event(&mut self, _root: &Path, event: Event) {
        match event {}
    }
    pub(super) fn luau_tick(&mut self, _root: &Path) {}
    pub(super) fn luau_after_check(&mut self, _root: &Path, _check: &Arc<Check>, _saved: bool) {}
    pub(super) fn luau_closed(&mut self, _root: &Path, _path: &Path) {}
}
