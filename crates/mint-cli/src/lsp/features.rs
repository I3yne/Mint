//! Navigation requests. Filled in by M5.
use super::server::Server;
use serde_json::Value;

impl Server {
    pub(super) fn document_symbols(&mut self, _params: &Value) -> Value {
        Value::Null
    }
    pub(super) fn definition(&mut self, id: &Value, _params: &Value) -> Option<Value> {
        Some(super::rpc::response(id, Value::Null))
    }
    pub(super) fn hover(&mut self, id: &Value, _params: &Value) -> Option<Value> {
        Some(super::rpc::response(id, Value::Null))
    }
    pub(super) fn cancel_request(&mut self, _params: &Value) {}
}
