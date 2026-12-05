//! Initial, unverified service/event side metadata generated from the API dump.
use crate::config::Side;
use crate::invariant::Invariant;
use std::{collections::BTreeMap, sync::OnceLock};

fn service_map() -> &'static BTreeMap<String, Vec<String>> {
    static SERVICES: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    SERVICES.get_or_init(|| {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/sides.json"))
                .invariant("generated side data");
        data["services"]
            .as_object()
            .invariant("services object")
            .iter()
            .map(|(name, data)| {
                (
                    name.clone(),
                    data["sides"]
                        .as_array()
                        .invariant("sides array")
                        .iter()
                        .filter_map(|s| s.as_str().map(str::to_owned))
                        .collect(),
                )
            })
            .collect()
    })
}
pub fn is_service(name: &str) -> bool {
    service_map().contains_key(name)
}
pub fn service_names() -> impl Iterator<Item = &'static str> {
    service_map().keys().map(String::as_str)
}
pub fn required_side(name: &str) -> Option<Side> {
    let sides = service_map().get(name)?;
    if sides.contains(&"server".to_owned()) && !sides.contains(&"client".to_owned()) {
        Some(Side::Server)
    } else if sides.contains(&"client".to_owned()) && !sides.contains(&"server".to_owned()) {
        Some(Side::Client)
    } else {
        None
    }
}
pub fn event_required_side(name: &str) -> Option<Side> {
    static EVENTS: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    let events = EVENTS.get_or_init(|| {
        let data: serde_json::Value =
            serde_json::from_str(include_str!("../../../data/events.json"))
                .invariant("generated event data");
        data["events"]
            .as_array()
            .invariant("events array")
            .iter()
            .filter_map(|event| {
                Some((
                    event["name"].as_str()?.to_owned(),
                    event["sides"]
                        .as_array()?
                        .iter()
                        .filter_map(|s| s.as_str().map(str::to_owned))
                        .collect(),
                ))
            })
            .collect()
    });
    let sides = events.get(name)?;
    if sides.contains(&"server".to_owned()) && !sides.contains(&"client".to_owned()) {
        Some(Side::Server)
    } else if sides.contains(&"client".to_owned()) && !sides.contains(&"server".to_owned()) {
        Some(Side::Client)
    } else {
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initial_service_and_event_sides() {
        assert_eq!(required_side("DataStoreService"), Some(Side::Server));
        assert_eq!(required_side("UserInputService"), Some(Side::Client));
        assert_eq!(required_side("Players"), None);
        assert!(is_service("Players"));
        assert_eq!(event_required_side("RenderStepped"), Some(Side::Client));
    }
}
